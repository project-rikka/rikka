use pixiv_api::Visibility;
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::hub::{Marking, Pixiv, Stage};
use crate::{brand, pages, rail, signing, viewer};

const BODY: &str = "pixiv-desk";
const SIGN_IN: usize = 0;
const CONNECTING: usize = 1;
const DESK: usize = 2;
const MARKING_WIDTH: f32 = 440.0;

pub(crate) fn body() -> (&'static str, social_kit::ViewId) {
    (BODY, Pixiv::here_id())
}

pub(crate) fn framed() -> Element {
    container(component(|pixiv: &Pixiv| pixiv, view))
        .on_chord(Key::Escape, Modifiers::NONE, Pixiv::escape)
        .on_chord(Key::ArrowLeft, Modifiers::ALT, Pixiv::back)
        .on_chord(Key::F(5), Modifiers::NONE, Pixiv::refresh_top)
        .on_chord(Key::Char('r'), Modifiers::CONTROL, Pixiv::refresh_top)
        .fill()
        .any()
}

impl Pixiv {
    pub(crate) fn escape(&mut self) {
        if self.here().marking.is_some() {
            self.close_marking();
        } else if self.here().search.suggestions.is_some() {
            self.close_suggestions();
        } else {
            self.back();
        }
    }
}

fn view(pixiv: &Pixiv) -> Element {
    let (rank, name, page) = match pixiv.stage() {
        Stage::SignIn => (
            SIGN_IN,
            "sign-in",
            component(|pixiv: &Pixiv| pixiv, signing::view).any(),
        ),
        Stage::Connecting => (
            CONNECTING,
            "connecting",
            component(|pixiv: &Pixiv| pixiv, connecting).any(),
        ),
        Stage::Desk => (DESK, "desk", component(|pixiv: &Pixiv| pixiv, desk).any()),
    };
    page_stack(rank, page.fill())
        .named(name)
        .fill()
        .background(palette().background)
        .any()
}

fn desk(_: &Pixiv) -> Element {
    let columns = row! {
        component(|pixiv: &Pixiv| pixiv, rail::view).fill_height();
        rule_upright();
        component(|pixiv: &Pixiv| pixiv, center).grow(1.0).fill_height();
    }
    .fill();
    let layers = vec![
        columns.build().keyed(body()),
        component(|pixiv: &Pixiv| pixiv, overlays).any(),
    ];
    column_of(layers).fill().any()
}

pub(crate) fn toast_banner(pixiv: &Pixiv) -> Option<Element> {
    pixiv.here().toast.as_ref().map(|toast| {
        banner(toast.message.clone())
            .symbol(MaterialSymbol::INFO)
            .tint(brand::accent())
            .on_dismiss(tr!("pixiv.dismiss"), Pixiv::dismiss_toast)
            .fill_width()
            .any()
    })
}

fn center(pixiv: &Pixiv) -> Element {
    column! {
        collapsible(toast_banner(pixiv)).fill_width();
        component(|pixiv: &Pixiv| pixiv, pages::view).grow(1.0).fill_width();
    }
    .fill()
    .any()
}

fn overlays(pixiv: &Pixiv) -> Element {
    let mut layers: Vec<Element> = Vec::new();
    if let Some(marking) = pixiv.here().marking.as_ref() {
        layers.extend(marking_sheet(marking));
    }
    if pixiv.here().viewer.viewing().is_some() {
        layers.push(
            component(|pixiv: &Pixiv| pixiv, viewer::lightbox)
                .position(0.0, 0.0)
                .fill()
                .transition(fade())
                .anchored(Anchor::covering(body())),
        );
    }
    column_of(layers).any()
}

fn marking_sheet(marking: &Marking) -> Vec<Element> {
    let picked = Visibility::ALL
        .iter()
        .position(|known| *known == marking.visibility)
        .unwrap_or(0);
    let tags: Vec<Element> = marking
        .tags
        .iter()
        .enumerate()
        .map(|(index, (name, registered))| {
            let face = button(text(format!("#{name}")).label().no_wrap()).small();
            let face = match registered {
                true => face.primary(),
                false => face.secondary(),
            };
            face.on_press(move |pixiv: &mut Pixiv| pixiv.mark_tag(index))
                .any()
        })
        .collect();
    let content = column! {
        text(tr!("pixiv.bookmark.edit")).title().bold();
        segmented(picked)
            .segments([tr!("pixiv.visibility.public"), tr!("pixiv.visibility.private")])
            .on_select(|pixiv: &mut Pixiv, index: usize| {
                pixiv.mark_visibility(Visibility::ALL.get(index).copied().unwrap_or_default());
            })
            .fill_width();
        text(tr!("pixiv.bookmark.tags")).label().semibold();
        match (marking.loading, tags.is_empty()) {
            (true, _) => container(spinner()).center().fill_width().any(),
            (false, true) => text(tr!("pixiv.bookmark.no-tags")).caption().muted().any(),
            (false, false) => row_of(tags).gap(Space::TIGHT).wrap_items().fill_width().any(),
        };
        row! {
            if marking.bookmarked {
                button(text(tr!("pixiv.bookmark.remove")))
                    .ghost()
                    .on_press(|pixiv: &mut Pixiv| pixiv.save_marking(false));
            }
            spacer().grow(1.0);
            button(text(tr!("pixiv.cancel"))).ghost().on_press(Pixiv::close_marking);
            button(text(tr!("pixiv.bookmark.save")))
                .primary()
                .enabled(!marking.loading)
                .on_press(|pixiv: &mut Pixiv| pixiv.save_marking(true));
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width();
    }
    .gap(Space::NORMAL)
    .padding(Inset::all(Space::LOOSE))
    .fill_width();
    sheet(content)
        .width(MARKING_WIDTH)
        .centered_on(body())
        .keyed("pixiv-marking")
        .on_dismiss(Pixiv::close_marking)
        .with_scrim()
}

fn connecting(pixiv: &Pixiv) -> Element {
    let name = pixiv
        .saved
        .iter()
        .find(|saved| Some(saved.key.as_str()) == pixiv.current_key())
        .map(|saved| saved.account.name.clone())
        .unwrap_or_default();
    let failure = pixiv.failure().map(str::to_owned);
    container(
        column! {
            icon(brand::mark()).extent(Length::px(40.0)).color(brand::accent());
            match &failure {
                Some(_) => icon(MaterialSymbol::CLOUD_OFF).extent(Length::px(32.0)).color(palette().danger).any(),
                None => spinner().any(),
            };
            text(tr!("pixiv.connecting", name = name.as_str())).heading().semibold();
            if let Some(failure) = failure.clone() {
                text(failure).caption().danger().align(TextAlign::Center).fill_width();
            }
            row! {
                if failure.is_some() {
                    button(text(tr!("pixiv.retry"))).primary().on_press(Pixiv::retry);
                }
                button(text(tr!("pixiv.accounts.add"))).ghost().on_press(Pixiv::sign_in);
            }
            .gap(Space::SNUG);
        }
        .gap(Space::NORMAL)
        .align_items(Align::Center)
        .width(420.0),
    )
    .center()
    .fill()
    .any()
}
