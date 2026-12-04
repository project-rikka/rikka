use rikka_proton_api::base64;
use rikka_proton_pgp::PublicKey;

use crate::property::Property;
use crate::scheme::{MimeType, PgpScheme};
use crate::vcard::VCard;

const KEY: &str = "KEY";
const ENCRYPT: &str = "X-PM-ENCRYPT";
const ENCRYPT_UNTRUSTED: &str = "X-PM-ENCRYPT-UNTRUSTED";
const SIGN: &str = "X-PM-SIGN";
const SCHEME: &str = "X-PM-SCHEME";
const MIME_TYPE: &str = "X-PM-MIMETYPE";

#[derive(Debug, Clone, Default)]
pub struct EmailPreferences {
    pub pinned_keys: Vec<PublicKey>,
    pub encrypt_to_pinned: Option<bool>,
    pub encrypt_to_untrusted: Option<bool>,
    pub sign: Option<bool>,
    pub scheme: Option<PgpScheme>,
    pub mime_type: Option<MimeType>,
}

impl EmailPreferences {
    #[must_use]
    pub fn for_group(card: &VCard, group: &str) -> EmailPreferences {
        let in_group = |name: &'static str| {
            card.properties_named(name)
                .find(move |property| property.in_group(group))
        };
        let flag = |name: &'static str| {
            in_group(name).and_then(|property| parse_bool(&property.text_value()))
        };

        let mut keys: Vec<&Property> = card
            .properties_named(KEY)
            .filter(|property| property.in_group(group))
            .collect();
        keys.sort_by_key(|property| property.pref().unwrap_or(u32::MAX));

        EmailPreferences {
            pinned_keys: keys.into_iter().filter_map(parse_pinned_key).collect(),
            encrypt_to_pinned: flag(ENCRYPT),
            encrypt_to_untrusted: flag(ENCRYPT_UNTRUSTED),
            sign: flag(SIGN),
            scheme: in_group(SCHEME)
                .and_then(|property| PgpScheme::from_name(&property.text_value())),
            mime_type: in_group(MIME_TYPE)
                .and_then(|property| MimeType::from_vcard(&property.text_value())),
        }
    }
}

fn parse_pinned_key(property: &Property) -> Option<PublicKey> {
    let value = property.raw_value().trim();
    let encoded = match value.split_once(',') {
        Some((_, encoded)) => encoded,
        None => value,
    };
    let compact: String = encoded
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    let bytes = base64::decode(compact).ok()?;
    if bytes.is_empty() {
        return None;
    }
    PublicKey::import(bytes).ok()
}

fn parse_bool(text_value: &str) -> Option<bool> {
    match text_value.trim().to_ascii_lowercase().as_str() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}
