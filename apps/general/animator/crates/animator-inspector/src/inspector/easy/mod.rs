mod automation;
mod key;

use rikka_app::prelude::*;
use rikka_widgets::column;

use crate::Desk;
use crate::inspector::morphs::morphs;
use crate::inspector::style::style;
use crate::inspector::{detail, dressed, parented};

pub(super) fn easy(desk: Desk<'_>) -> impl View {
    let keying = match desk.chosen_morph() {
        Some(_) => motion::swap("curve", detail(desk)),
        None => motion::swap("key", key::key(desk)),
    };
    column! {
        keying;
        rule();
        if let Some(morphs) = morphs(desk) {
            motion::unfold(
                "morphs",
                column! {
                    morphs;
                    rule();
                }
                .gap(Space::SNUG)
                .fill_width(),
            );
        }
        if let Some(dressed) = dressed(desk) {
            dressed;
        }
        if let Some(parented) = parented(desk) {
            parented;
        }
        automation::automation(desk);
        rule();
        style(desk);
    }
    .gap(Space::SNUG)
    .fill_width()
}
