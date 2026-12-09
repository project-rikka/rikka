use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Revision {
    V2024_11_05,
    V2025_03_26,
    V2025_06_18,
    V2025_11_25,
    V2026_07_28,
}

impl Revision {
    pub const LATEST: Revision = Revision::V2026_07_28;

    pub const LATEST_LEGACY: Revision = Revision::V2025_11_25;

    pub const NEWEST_FIRST: [Revision; 5] = [
        Revision::V2026_07_28,
        Revision::V2025_11_25,
        Revision::V2025_06_18,
        Revision::V2025_03_26,
        Revision::V2024_11_05,
    ];

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Revision::V2024_11_05 => "2024-11-05",
            Revision::V2025_03_26 => "2025-03-26",
            Revision::V2025_06_18 => "2025-06-18",
            Revision::V2025_11_25 => "2025-11-25",
            Revision::V2026_07_28 => "2026-07-28",
        }
    }

    #[must_use]
    pub fn parse(text: &str) -> Option<Revision> {
        Revision::NEWEST_FIRST
            .into_iter()
            .find(|revision| revision.as_str() == text)
    }

    #[must_use]
    pub fn is_modern(self) -> bool {
        self >= Revision::V2026_07_28
    }

    #[must_use]
    pub fn newest_modern<'a>(offered: impl IntoIterator<Item = &'a str>) -> Option<Revision> {
        offered
            .into_iter()
            .filter_map(Revision::parse)
            .filter(|revision| revision.is_modern())
            .max()
    }
}

impl std::fmt::Display for Revision {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl Serialize for Revision {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for Revision {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Revision, D::Error> {
        let text = String::deserialize(deserializer)?;
        Revision::parse(&text)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown protocol version {text}")))
    }
}
