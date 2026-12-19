use serde::Deserialize;

use super::{Illust, Tag, WireIllust, nullable};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TrendTag {
    pub tag: Tag,
    pub illust: Option<Illust>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireTrendTag {
    #[serde(default, deserialize_with = "nullable")]
    tag: String,
    #[serde(default, deserialize_with = "nullable")]
    translated_name: Option<String>,
    #[serde(default)]
    illust: Option<WireIllust>,
}

impl From<WireTrendTag> for TrendTag {
    fn from(wire: WireTrendTag) -> TrendTag {
        TrendTag {
            tag: Tag {
                name: wire.tag,
                translated: wire.translated_name.filter(|text| !text.is_empty()),
            },
            illust: wire
                .illust
                .map(Illust::from)
                .filter(|illust| illust.visible),
        }
    }
}
