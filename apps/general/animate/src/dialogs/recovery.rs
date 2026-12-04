use rikka_app::prelude::*;

use super::STAGE;
use crate::animate::{Animate, Stale};
use crate::wording;

const WIDTH: f32 = 420.0;

pub(super) fn sheet(stale: &Stale) -> Vec<Element> {
    let body = match stale.origin() {
        Some(origin) => tr!(
            "animate.recovery.body_named",
            name = wording::file_name(origin).as_str()
        ),
        None => tr!("animate.recovery.body"),
    };
    dialog(tr!("animate.recovery.title"), text(body).fill_width())
        .aside(
            button(text(tr!("animate.recovery.discard")))
                .danger()
                .on_press(Animate::discard_recovery),
        )
        .cancel(tr!("animate.recovery.later"), Animate::postpone_recovery)
        .accept(tr!("animate.recovery.restore"), Animate::restore_recovery)
        .width(WIDTH)
        .keyed("animate-recovery")
        .centered_on(STAGE)
        .with_scrim()
}
