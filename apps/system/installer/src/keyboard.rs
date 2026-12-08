use std::collections::BTreeMap;

use installer_core::Keyboard;
use rikka_settings::seam::Settings;
use rikka_settings::session::ime;

pub(crate) fn sources(keyboard: &Keyboard) -> Vec<BTreeMap<&'static str, &'static str>> {
    keyboard
        .layouts()
        .into_iter()
        .map(|(layout, variant)| {
            let mut source = BTreeMap::from([(ime::LAYOUT, layout)]);
            if !variant.is_empty() {
                source.insert(ime::VARIANT, variant);
            }
            source
        })
        .collect()
}

pub(crate) fn type_with(keyboard: &'static Keyboard) -> Result<(), String> {
    let mut settings = Settings::adopt(ime::DOMAIN).map_err(|error| error.to_string())?;
    settings
        .set(ime::SOURCES, sources(keyboard))
        .map_err(|error| error.to_string())
}
