use std::path::Path;

use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::labels;
use crate::workbench::{FrameId, Workbench};

const GLYPH: f32 = 34.0;
const WIDTH: f32 = 460.0;

pub(crate) fn view(root: &Path, frame: FrameId) -> impl View {
    container(
        column! {
            icon(MaterialSymbol::SHIELD).extent(Length::px(GLYPH)).color(palette().accent);
            text(tr!("ade.trust.title", project = &labels::file_name(root)))
                .title()
                .align(TextAlign::Center);
            text(root.display().to_string())
                .label()
                .muted()
                .align(TextAlign::Center);
            text(tr!("ade.trust.body")).body().align(TextAlign::Center);
            row! {
                button(text(tr!("ade.trust.decline")))
                    .on_press(move |workbench: &mut Workbench| workbench.decline(frame));
                button(text(tr!("ade.trust.accept")))
                    .primary()
                    .on_press(move |workbench: &mut Workbench| workbench.trust(frame));
            }
            .gap(Space::SNUG);
        }
        .gap(Space::ROOMY)
        .align_items(Align::Center)
        .width(WIDTH),
    )
    .center()
    .fill()
    .padding(Space::WIDE)
}
