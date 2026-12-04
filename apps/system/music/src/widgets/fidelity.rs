use music_core::Fidelity;
use rikka_app::prelude::*;
use rikka_widgets::row;

use crate::wording;

pub(crate) fn fidelity_badge(fidelity: Fidelity) -> Option<Badge> {
    let (message, tint) = match (fidelity.is_high(), fidelity.lossless) {
        (true, _) => (tr!("music.fidelity.high"), palette().accent),
        (false, true) => (tr!("music.fidelity.lossless"), palette().text_muted),
        (false, false) => return None,
    };
    Some(badge(message).tint(tint))
}

pub(crate) fn high(fidelity: Option<Fidelity>) -> Option<Badge> {
    fidelity.filter(Fidelity::is_high).and_then(fidelity_badge)
}

pub(crate) fn fidelity_label(fidelity: Fidelity) -> impl View {
    row! {
        fidelity_badge(fidelity).map(|badge| badge.shrink(0.0));
        text(wording::fidelity(fidelity))
            .caption()
            .muted()
            .no_wrap()
            .min_width(0.0);
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .min_width(0.0)
}
