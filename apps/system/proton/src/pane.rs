use std::ops::RangeInclusive;
use std::sync::atomic::{AtomicU64, Ordering};

use proton_session::ErrorBanner;
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

pub(crate) const SIDEBAR: f32 = 232.0;
pub(crate) const LISTING: f32 = 372.0;
pub(crate) const AVATAR: f32 = 32.0;

pub(crate) fn fresh_key() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

pub(crate) fn input(label: impl Into<Label>, control: impl View) -> Flex {
    column! {
        text(label).caption().muted().no_wrap();
        control;
    }
    .gap(Space::TIGHT)
    .fill_width()
}

pub(crate) fn prose(document: &TextDocument, heights: RangeInclusive<f32>) -> Container {
    framed(
        text_editor(document)
            .family(Family::parse("sans-serif"))
            .fits_text(heights),
    )
}

pub(crate) fn code(document: &TextDocument, heights: RangeInclusive<f32>) -> Container {
    framed(text_editor(document).fits_text(heights))
}

fn framed(editor: TextEditor) -> Container {
    container(editor.gutter(false).fill_width())
        .background(palette().surface_variant)
        .border(1.0, palette().outline)
        .radius(Corner::Control)
        .fill_width()
}

pub(crate) fn heading(label: impl Into<Label>) -> Text {
    text(label).label().semibold().no_wrap()
}

pub(crate) fn toolbar(content: impl View) -> Container {
    container(content)
        .padding(Inset::xy(12.0, 8.0))
        .fill_width()
}

pub(crate) fn working(label: impl Into<Label>) -> Container {
    container(
        row! {
            spinner().extent(Length::px(15.0));
            text(label).caption().muted().no_wrap();
        }
        .gap(Space::SNUG)
        .align_items(Align::Center),
    )
    .center()
    .fill()
}

pub(crate) fn error_banner<T: 'static>(
    error: &ErrorBanner,
    of: fn(&mut T) -> &mut ErrorBanner,
) -> Collapsible {
    let shown = error.message().map(|message| {
        container(
            container(
                row! {
                    icon(MaterialSymbol::ERROR)
                        .extent(Length::px(16.0))
                        .color(palette().danger);
                    motion::swap(message.to_owned(), text(message.to_owned()).caption())
                        .grow(1.0);
                    button(icon(MaterialSymbol::CLOSE).extent(Length::px(14.0)))
                        .ghost()
                        .small()
                        .icon_only()
                        .on_press(move |owner: &mut T| of(owner).clear());
                }
                .gap(Space::SNUG)
                .align_items(Align::Center)
                .fill_width(),
            )
            .background(palette().danger.with_alpha(0.12))
            .radius(Corner::Panel)
            .padding(Inset::xy(12.0, 6.0))
            .fill_width(),
        )
        .padding(Inset::xy(12.0, 6.0))
        .fill_width()
    });
    collapsible(shown).fill_width()
}

pub(crate) fn fact(name: impl Into<Label>, value: impl Into<Label>) -> impl View {
    row! {
        text(name).caption().muted().width(148.0);
        text(value).caption().grow(1.0);
    }
    .gap(Space::SNUG)
    .fill_width()
}

pub(crate) fn header<Marker>(
    title: impl Into<Label>,
    back: impl rikka_ui::IntoHandler<(), (), Marker>,
    trailing: impl View,
) -> Container {
    toolbar(
        row! {
            button(icon(MaterialSymbol::ARROW_BACK).extent(Length::px(15.0)))
                .ghost()
                .small()
                .icon_only()
                .on_press(back);
            text(title).label().semibold().grow(1.0);
            trailing;
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width(),
    )
}

pub(crate) fn labelled(symbol: MaterialSymbol, label: impl Into<Label>) -> impl View {
    row! {
        icon(symbol).extent(Length::px(15.0));
        text(label).caption().no_wrap();
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center)
}

#[derive(Debug, Default)]
pub(crate) struct Seeking(bool);

impl Seeking {
    pub(crate) fn begin(&mut self) {
        self.0 = true;
    }

    pub(crate) fn is_active(&self) -> bool {
        self.0
    }

    pub(crate) fn end(&mut self) {
        if !self.0 {
            skip_view();
            return;
        }
        self.0 = false;
    }
}
