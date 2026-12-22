use std::collections::BTreeMap;
use std::fmt;
use std::marker::PhantomData;

use rikka_types::Color;
use serde::de::{IgnoredAny, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};

pub trait ColorKey: Copy + Ord + fmt::Debug + 'static {
    const ALL: &'static [Self];

    fn slug(self) -> &'static str;

    #[must_use]
    fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|key| key.slug() == slug)
    }
}

#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct Overrides<K: ColorKey> {
    colors: BTreeMap<K, Color>,
}

impl<K: ColorKey> Default for Overrides<K> {
    fn default() -> Self {
        Self {
            colors: BTreeMap::new(),
        }
    }
}

impl<K: ColorKey> Overrides<K> {
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn get(&self, key: K) -> Option<Color> {
        self.colors.get(&key).copied()
    }

    pub fn set(&mut self, key: K, color: Color) {
        self.colors.insert(key, color);
    }

    pub fn clear(&mut self, key: K) {
        self.colors.remove(&key);
    }

    pub fn with(mut self, key: K, color: Color) -> Self {
        self.set(key, color);
        self
    }

    pub fn iter(&self) -> impl Iterator<Item = (K, Color)> + '_ {
        self.colors.iter().map(|(key, color)| (*key, *color))
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.colors.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.colors.is_empty()
    }

    pub(crate) fn take(&mut self, key: K) -> Option<Color> {
        self.colors.remove(&key)
    }
}

impl<K: ColorKey> FromIterator<(K, Color)> for Overrides<K> {
    fn from_iter<I: IntoIterator<Item = (K, Color)>>(iter: I) -> Self {
        Self {
            colors: iter.into_iter().collect(),
        }
    }
}

impl<'de, K: ColorKey> Deserialize<'de> for Overrides<K> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(Table(PhantomData))
    }
}

struct Table<K>(PhantomData<K>);

impl<'de, K: ColorKey> Visitor<'de> for Table<K> {
    type Value = Overrides<K>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a table of colors")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut overrides = Overrides::new();
        while let Some(name) = map.next_key::<String>()? {
            let Some(key) = K::from_slug(&name) else {
                map.next_value::<IgnoredAny>()?;
                continue;
            };
            let value = map.next_value::<String>()?;
            let color = Color::parse_hex(&value).ok_or_else(|| {
                serde::de::Error::custom(format_args!(
                    "invalid hex color `{value}` for `{name}`: expected #rgb, #rgba, #rrggbb, or #rrggbbaa"
                ))
            })?;
            overrides.set(key, color);
        }
        Ok(overrides)
    }
}
