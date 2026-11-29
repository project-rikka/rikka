use std::hash::Hash;

use crate::prelude::*;

pub(crate) fn notice(key: impl Hash, banner: Banner) -> Element {
    motion::unfold(
        key,
        container(banner)
            .surface()
            .radius(Corner::Panel)
            .padding(Space::NORMAL),
    )
}
