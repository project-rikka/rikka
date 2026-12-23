use ade_computer::{Display, Status};
use rikka_app::prelude::*;
use rikka_widgets::column;

use crate::notice::notice;
use crate::project::live::{Canvas, Live};

const EDGE: f32 = 8.0;

const SCREEN: &str = "ade-screen";

const GLYPH: f32 = 16.0;

#[derive(Debug, Default)]
pub(crate) struct Machine {
    standing: Status,
    canvas: Canvas,
    lit: bool,
    lost: bool,
}

impl Machine {
    pub(crate) fn canvas(&self) -> Canvas {
        self.canvas.clone()
    }

    pub(crate) fn stands(&mut self, standing: Status) {
        self.standing = standing;
        self.lost = false;
        if !standing.is_visible() {
            self.lit = false;
            self.canvas.darken();
        }
    }

    pub(crate) fn is_shown(&self) -> bool {
        self.standing.is_visible() && self.standing.display().is_some()
    }

    pub(crate) fn lost(&mut self) {
        self.lost = true;
    }

    pub(crate) fn light(&mut self) {
        self.lit = true;
    }
}

pub(super) fn view(machine: &Machine) -> Element {
    let Some(display) = machine.standing.display() else {
        return Element::empty();
    };
    column! {
        collapsible(machine.lost.then(|| {
                container(notice(
                    MaterialSymbol::VISIBILITY_OFF,
                    tr!("ade.machine.lost"),
                    palette().danger,
                ))
                .padding(Inset::xy(EDGE, 0.0))
                .fill_width()
            })).fill_width();
        match machine.lit {
            true => screen(machine, display),
            false => waiting(),
        }
        .keyed(SCREEN);
    }
    .grow(1.0)
    .fill_width()
    .any()
}

fn screen(machine: &Machine, display: Display) -> Element {
    container(
        Element::new(Live::new(
            machine.canvas.clone(),
            display.capture_size(),
            !machine.lost,
        ))
        .fill(),
    )
    .padding(Space::SNUG)
    .grow(1.0)
    .fill_width()
    .any()
}

fn waiting() -> Element {
    container(
        column! {
            spinner().extent(Length::px(GLYPH));
            text(tr!("ade.machine.waiting")).caption().muted();
        }
        .gap(Space::SNUG)
        .align_items(Align::Center),
    )
    .center()
    .grow(1.0)
    .fill_width()
    .any()
}
