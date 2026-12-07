use rikka_app::prelude::*;

use crate::performance::graph::trace;
use crate::performance::history::History;

const GAP: f32 = 6.0;
const ACROSS: usize = 8;

pub(crate) fn cores(series: &[History], colour: Color) -> Flex {
    let across = ACROSS.min(series.len()).max(1);
    let rows = series.chunks(across).map(|chunk| {
        let cells = chunk
            .iter()
            .map(|history| {
                trace(history, 1.0, colour)
                    .framed()
                    .grow(1.0)
                    .height(Length::FILL)
                    .build()
            })
            .chain((chunk.len()..across).map(|_| spacer().grow(1.0).build()));
        row_of(cells).gap(GAP).grow(1.0).fill_width()
    });
    column_of(rows).gap(GAP)
}
