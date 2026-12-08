mod curve;
mod easy;
mod liquid;
mod morphs;
mod physics;
mod presets;
mod prop;
mod style;
mod wind;

use animate_cast::{PropRole, Subject};
use rikka_app::prelude::*;
use rikka_model::mmd::VmdCurve;
use rikka_widgets::{column, row};

use crate::{Desk, Pane, wording};
use curve::CurveEditor;

pub(crate) const WIDTH: f32 = 340.0;
const EDITOR: f32 = 240.0;
const CHANNEL_WIDTH: f32 = 120.0;

pub fn inspector(
    desk: Desk<'_>,
    node: Option<impl FnOnce() -> Element>,
    sound: impl FnOnce() -> Option<Element>,
) -> impl View {
    let panes: Vec<Pane> = Pane::ALL
        .into_iter()
        .filter(|pane| *pane != Pane::Node || node.is_some())
        .collect();
    let (pane, body) = match (desk.controls().pane, node) {
        (Pane::Node, Some(node)) => (Pane::Node, node()),
        (Pane::Physics, _) => (Pane::Physics, scrolled(physics::physics(desk))),
        (Pane::Motion | Pane::Node, _) => (Pane::Motion, scrolled(motion(desk, sound))),
    };
    let chosen = panes
        .iter()
        .position(|candidate| *candidate == pane)
        .unwrap_or(0);
    let page = Pane::ALL
        .iter()
        .position(|candidate| *candidate == pane)
        .unwrap_or(0);
    let shown = panes.len();
    let tabs = segmented(chosen)
        .segments(panes.iter().copied().map(wording::pane))
        .control_size(ControlSize::Small)
        .on_select(desk.act_with(move |studio, index: usize| {
            if let Some(pane) = panes.get(index) {
                studio.show_pane(*pane);
            }
        }))
        .fill_width();
    let page = page_stack(page, body).grow(1.0).fill_width();
    container(
        column_of([
            container(motion::swap(shown, tabs))
                .padding(Inset::all(12.0))
                .fill_width()
                .any(),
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
        return (
            "prop",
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
    (
        "detail",
        column! {
            if let Some(styled) = styled {
                styled;
            }
            if let Some(listed) = listed {
                listed;
            }
            detail(desk);
        }
        .gap(Space::SNUG)
        .fill_width()
        .any(),
    )
}

fn detail(desk: Desk<'_>) -> impl View {
    let shown_curve = desk.shown_curve();
    column! {
        text(tr!("animate.inspector.interpolation")).bold();
        row! {
            channel_picker(desk);
            spacer().grow(1.0);
            text(tr!("animate.inspector.linked")).caption().no_wrap();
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
        text(tr!("animate.inspector.presets")).bold();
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
