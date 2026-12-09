use rikka_app::prelude::*;

use super::STAGE;
use crate::animator::{Animator, Stale};
use crate::wording;

const WIDTH: f32 = 420.0;

pub(super) fn sheet(stale: &Stale) -> Vec<Element> {
    let body = match stale.origin() {
        Some(origin) => tr!(
            "animator.recovery.body_named",
            name = wording::file_name(origin).as_str()
        ),
        None => tr!("animator.recovery.body"),
    };
    dialog(tr!("animator.recovery.title"), text(body).fill_width())
        .aside(
            button(text(tr!("animator.recovery.discard")))
                .danger()
                .on_press(Animator::discard_recovery),
        )
        .cancel(tr!("animator.recovery.later"), Animator::postpone_recovery)
        .accept(tr!("animator.recovery.restore"), Animator::restore_recovery)
        .width(WIDTH)
        .keyed("animator-recovery")
        .centered_on(STAGE)
        .with_scrim()
}
