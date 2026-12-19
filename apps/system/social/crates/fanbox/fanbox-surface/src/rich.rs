use rikka_app::prelude::*;
use social_kit::Rich;

use crate::brand;
use crate::hub::Fanbox;

const LEADING: f32 = 1.7;

pub(crate) fn rich(content: &Rich, size: f32, subject: impl std::hash::Hash) -> Element {
    social_surface::rich(
        content,
        size,
        LEADING,
        brand::link(),
        rikka_ui::hash_of(("fanbox", subject)),
        Fanbox::follow_url,
    )
}
