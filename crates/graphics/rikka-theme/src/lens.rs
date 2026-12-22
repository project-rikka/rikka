use std::collections::BTreeMap;

use rikka_types::Lens;
use serde::de::{Error as _, IgnoredAny};
use serde::{Deserialize, Deserializer};

pub(crate) struct LensKey {
    pub(crate) name: &'static str,
    pub(crate) get: fn(Lens) -> f32,
    set: fn(Lens, f32) -> Lens,
}

pub(crate) const KEYS: [LensKey; 9] = [
    LensKey {
        name: "bevel",
        get: Lens::bevel,
        set: Lens::with_bevel,
    },
    LensKey {
        name: "depth",
        get: Lens::depth,
        set: Lens::with_depth,
    },
    LensKey {
        name: "frost",
        get: Lens::frost,
        set: Lens::with_frost,
    },
    LensKey {
        name: "index",
        get: Lens::ior,
        set: Lens::with_ior,
    },
    LensKey {
        name: "dispersion",
        get: Lens::dispersion,
        set: Lens::with_dispersion,
    },
    LensKey {
        name: "adapt",
        get: Lens::adapt,
        set: Lens::with_adapt,
    },
    LensKey {
        name: "vibrancy",
        get: Lens::vibrancy,
        set: Lens::with_vibrancy,
    },
    LensKey {
        name: "highlight",
        get: Lens::highlight,
        set: Lens::with_highlight,
    },
    LensKey {
        name: "rim",
        get: Lens::rim,
        set: Lens::with_rim,
    },
];

#[derive(Deserialize)]
#[serde(untagged)]
enum Field {
    Number(f32),
    Other(IgnoredAny),
}

pub(crate) fn table<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Lens>, D::Error> {
    let fields = BTreeMap::<String, Field>::deserialize(deserializer)?;
    let lens = KEYS
        .iter()
        .try_fold(Lens::new(), |lens, key| match fields.get(key.name) {
            Some(Field::Number(value)) => Ok((key.set)(lens, *value)),
            Some(Field::Other(_)) => Err(D::Error::custom(format_args!(
                "invalid lens `{}`: expected a number",
                key.name
            ))),
            None => Ok(lens),
        })?;
    Ok(Some(lens))
}
