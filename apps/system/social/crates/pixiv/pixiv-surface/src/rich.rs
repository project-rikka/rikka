use rikka_app::prelude::*;
use social_kit::Rich;

use crate::brand;
use crate::hub::Pixiv;

const LEADING: f32 = 1.6;

pub(crate) fn rich(content: &Rich, size: f32, subject: impl std::hash::Hash) -> Element {
    social_surface::rich(
        content,
        size,
        LEADING,
        brand::accent(),
        rikka_ui::hash_of(("pixiv", subject)),
        Pixiv::follow_url,
    )
}
