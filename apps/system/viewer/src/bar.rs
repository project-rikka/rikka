use rikka_app::prelude::*;
use rikka_file_kind::{Neighbours, Step};
use rikka_file_view::{description, readout, tool};

use crate::open_file::OpenFile;
use crate::viewer::Viewer;

pub(crate) fn status(
    file: &OpenFile,
    neighbours: Option<&Neighbours>,
    stepping_blocked: bool,
    trailing: Option<Element>,
) -> impl View {
    row! {
        if let Some(neighbours) = neighbours.filter(|neighbours| neighbours.count() > 1) {
            motion::advance("navigation", navigation(neighbours, stepping_blocked));
        }
        motion::roll(
            file.name().to_owned(),
            text(file.name()).label().medium().no_wrap(),
        );
        file.media().map(description);
        spacer();
        trailing;
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
}

fn navigation(neighbours: &Neighbours, stepping_blocked: bool) -> impl View {
    let step = |symbol, step: Step| {
        tool(
            symbol,
            move |viewer: &mut Viewer| viewer.step(step),
            !stepping_blocked && neighbours.step(step).is_some(),
        )
    };

    let position = format!("{} / {}", neighbours.index() + 1, neighbours.count());

    row! {
        step(MaterialSymbol::CHEVRON_LEFT, Step::Previous);
        step(MaterialSymbol::CHEVRON_RIGHT, Step::Next);
        readout(position, palette().text_muted)
            .odometer(Counting::Value(neighbours.index() as f64));
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center)
}
