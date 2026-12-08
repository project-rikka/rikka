use rikka_app::prelude::*;

use crate::widgets::{INDENT, ROW};

const TWISTY: f32 = 14.0;
const TWISTIE_SIDE: f32 = 9.0;

pub(crate) fn twisty(open: bool) -> Container {
    container(twistie(open, TWISTIE_SIDE, palette().text_muted))
        .center()
        .size(TWISTY, ROW)
}

pub(crate) fn row(depth: usize, twisty: Option<Element>, content: Element) -> Element {
    row_of([
        spacer().width(depth as f32 * INDENT).any(),
        twisty.unwrap_or_else(|| spacer().width(TWISTY).any()),
        content,
    ])
    .align_items(Align::Center)
    .min_width(0.0)
    .fill_width()
    .any()
}
