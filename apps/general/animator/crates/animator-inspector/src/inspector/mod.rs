mod cut;
mod device;
mod easy;
mod garment;
mod liquid;
mod morphs;
mod outside;
mod physics;
mod presets;
mod prop;
mod screen;
mod style;
mod wardrobe;
mod wind;

use animator_cast::{PropRole, Subject};
use rikka_app::prelude::*;
use rikka_model::mmd::VmdCurve;
use rikka_widgets::{column, row};

pub use outside::outside_parents;

use crate::{Desk, Pane, wording};
use animator_ui::CurveEditor;

pub(crate) const WIDTH: f32 = 340.0;
const EDITOR: f32 = 240.0;
const CHANNEL_WIDTH: f32 = 120.0;

pub fn inspector(
    desk: Desk<'_>,
    effects: impl FnOnce() -> Element,
    sound: impl FnOnce() -> Option<Element>,
) -> impl View {
    let pane = desk.controls().pane;
    let body = match pane {
        Pane::Motion => scrolled(motion(desk, sound)),
        Pane::Effects => effects(),
        Pane::Physics => scrolled(physics::physics(desk)),
    };
    let page = Pane::ALL
        .iter()
        .position(|candidate| *candidate == pane)
        .unwrap_or(0);
    let tabs = segmented(page)
        .segments(Pane::ALL.map(wording::pane))
        .control_size(ControlSize::Small)
        .on_select(desk.act_with(|studio, index: usize| {
            if let Some(pane) = Pane::ALL.get(index) {
                studio.show_pane(*pane);
            }
        }))
        .fill_width();
    let page = page_stack(page, body).grow(1.0).fill_width();
    container(
        column_of([
            container(tabs).padding(Inset::all(12.0)).fill_width().any(),
            rule().any(),
            page.any(),
        ])
        .fill(),
    )
    .background(palette().surface)
    .width(WIDTH)
    .fill_height()
}

fn scrolled(body: Element) -> Element {
    scrollable(container(body).padding(Inset::all(12.0)).fill_width())
        .fill()
        .any()
}

fn motion(desk: Desk<'_>, sound: impl FnOnce() -> Option<Element>) -> Element {
    let (layout, body) = layout(desk, sound);
    motion::swap((layout, desk.subject()), body)
}

fn layout(desk: Desk<'_>, sound: impl FnOnce() -> Option<Element>) -> (&'static str, Element) {
    if let Some(Subject::Sound(_)) = desk.subject()
        && let Some(placement) = sound()
    {
        return (
            "sound",
            column! {
                placement;
                rule();
                detail(desk);
            }
            .gap(Space::SNUG)
            .fill_width()
            .any(),
        );
    }
    if let Some(placement) = desk
        .subject()
        .and_then(PropRole::of)
        .and_then(|role| prop::prop(desk, role))
    {
        let dressed = dressed(desk);
        return (
            "prop",
            column! {
                placement;
                rule();
                if let Some(dressed) = dressed {
                    dressed;
                }
                detail(desk);
            }
            .gap(Space::SNUG)
            .fill_width()
            .any(),
        );
    }
    if desk.subject() == Some(Subject::Camera) {
        return (
            "camera",
            column! {
                cut::cuts(desk);
                outside::follow(desk);
                rule();
                detail(desk);
            }
            .gap(Space::SNUG)
            .fill_width()
            .any(),
        );
    }
    if desk.subject() == Some(Subject::Wind) {
        return (
            "wind",
            column! {
                wind::wind(desk);
                rule();
                detail(desk);
            }
            .gap(Space::SNUG)
            .fill_width()
            .any(),
        );
    }
    if let Some(emitter) = desk.chosen_emitter() {
        return (
            "liquid",
            column! {
                liquid::liquid(desk, emitter);
                rule();
                detail(desk);
            }
            .gap(Space::SNUG)
            .fill_width()
            .any(),
        );
    }
    if desk.is_easy_mode() {
        return ("easy", easy::easy(desk).any());
    }
    let styled = desk.automation().is_some().then(|| {
        motion::unfold(
            "style",
            column! {
                style::style(desk);
                rule();
            }
            .gap(Space::SNUG)
            .fill_width(),
        )
    });
    let listed = morphs::morphs(desk).map(|morphs| {
        motion::unfold(
            "morphs",
            column! {
                morphs;
                rule();
            }
            .gap(Space::SNUG)
            .fill_width(),
        )
    });
    let parented = parented(desk);
    let dressed = dressed(desk);
    (
        "detail",
        column! {
            if let Some(styled) = styled {
                styled;
            }
            if let Some(listed) = listed {
                listed;
            }
            if let Some(dressed) = dressed {
                dressed;
            }
            if let Some(parented) = parented {
                parented;
            }
            detail(desk);
        }
        .gap(Space::SNUG)
        .fill_width()
        .any(),
    )
}

fn dressed(desk: Desk<'_>) -> Option<Element> {
    let wardrobe = wardrobe::wardrobe(desk)?;
    Some(motion::unfold(
        "wardrobe",
        column! {
            wardrobe;
            rule();
        }
        .gap(Space::SNUG)
        .fill_width(),
    ))
}

fn parented(desk: Desk<'_>) -> Option<Element> {
    let Some(Subject::Figure(id)) = desk.subject() else {
        return None;
    };
    let parents = outside::outside_parents(desk, id)?;
    Some(motion::unfold(
        "outside",
        column! {
            parents;
            rule();
        }
        .gap(Space::SNUG)
        .fill_width(),
    ))
}

fn detail(desk: Desk<'_>) -> impl View {
    let shown_curve = desk.shown_curve();
    column! {
        text(tr!("animator.inspector.interpolation")).bold();
        row! {
            channel_picker(desk);
            spacer().grow(1.0);
            text(tr!("animator.inspector.linked")).caption().no_wrap();
            switch(desk.controls().linked)
                .control_size(ControlSize::Small)
                .on_toggle(desk.act_with(move |studio, linked| studio.controls_mut().linked = linked));
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .fill_width();
        Element::new(CurveEditor::new(
            shown_curve,
            desk.act_with(move |studio, curve: VmdCurve| studio.bend(curve)),
        ))
        .width(EDITOR)
        .height(EDITOR + 20.0)
        .align_self(Align::Center);
        rule();
        text(tr!("animator.inspector.presets")).bold();
        presets::presets(desk.reach(), shown_curve);
    }
    .gap(Space::SNUG)
    .fill_width()
}

fn channel_picker(desk: Desk<'_>) -> impl View {
    let channels = desk.channels();
    let chosen = channels
        .iter()
        .position(|channel| *channel == desk.channel());
    combo(chosen)
        .options(channels.iter().map(|channel| wording::channel(*channel)))
        .on_select(desk.act_with(move |studio, index| studio.choose_channel(index)))
        .enabled(!desk.controls().linked)
        .focusless()
        .control_size(ControlSize::Small)
        .width(CHANNEL_WIDTH)
}
