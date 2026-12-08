use std::sync::{Arc, LazyLock};

use rikka_app::prelude::*;

static STANDING: LazyLock<Arc<[u8]>> =
    LazyLock::new(|| Arc::from(&include_bytes!(env!("RIKKA_INSTALLER_STANDING"))[..]));

static ICON: LazyLock<Arc<[u8]>> =
    LazyLock::new(|| Arc::from(&include_bytes!(env!("RIKKA_INSTALLER_ICON"))[..]));

pub(crate) const STANDING_ASPECT: f32 = 585.0 / 1600.0;

pub(crate) fn standing() -> ImageSource {
    ImageSource::Bytes(STANDING.clone())
}

pub(crate) fn icon() -> ImageSource {
    ImageSource::Bytes(ICON.clone())
}
