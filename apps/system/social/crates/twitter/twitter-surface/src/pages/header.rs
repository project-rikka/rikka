use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::app::Twitter;

const BAR: f32 = 53.0;

pub(crate) fn bar(
    twitter: &Twitter,
    title: impl Into<Label>,
    subtitle: Option<String>,
) -> impl View {
    let back = twitter.nav().can_go_back().then(|| {
        button(icon(MaterialSymbol::ARROW_BACK).extent(Length::px(20.0)))
            .ghost()
            .icon_only()
            .on_press(Twitter::back)
            .tooltip(tr!("twitter.back"))
    });
    row! {
        back;
        column! {
            text(title.into()).title().bold().no_wrap();
            if let Some(subtitle) = subtitle {
                text(subtitle).caption().muted().no_wrap();
            }
        }
        .grow(1.0);
    }
    .gap(Space::LOOSE)
    .align_items(Align::Center)
    .padding(Inset::xy(Space::NORMAL, Space::TIGHT))
    .height(BAR)
    .fill_width()
}

pub(crate) struct Tabs {
    pub(crate) selected: usize,
    pub(crate) strip: Element,
}

pub(crate) fn tabs<Marker>(
    selected: usize,
    labels: impl IntoIterator<Item = Label>,
    on_select: impl IntoHandler<(usize,), (), Marker>,
) -> Tabs {
    let strip = container(
        segmented(selected)
            .segments(labels)
            .on_select(on_select)
            .fill_width(),
    )
    .padding(Inset::edges(
        Space::NONE,
        Space::NORMAL,
        Space::SNUG,
        Space::NORMAL,
    ))
    .fill_width()
    .any();
    Tabs { selected, strip }
}
