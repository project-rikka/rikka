use std::collections::HashMap;

use serde::Deserialize;

use crate::error::{Error, Result};

const REALM_ID_LENGTH: usize = 16;
const PUBLIC_KEY_LENGTH: usize = 32;
const STANDARD_PIN_HASHING: &str = "Standard2019";

#[derive(Clone, PartialEq, Eq)]
pub struct Realm {
    pub id: [u8; REALM_ID_LENGTH],
    pub address: String,
    pub public_key: Option<[u8; PUBLIC_KEY_LENGTH]>,
    pub token: String,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Configuration {
    pub realms: Vec<Realm>,
    pub recover_threshold: usize,
    pub register_threshold: usize,
    pub fast_pin_hashing: bool,
}

#[derive(Deserialize)]
struct RealmJson {
    id: String,
    address: String,
    #[serde(default)]
    public_key: Option<String>,
}

#[derive(Deserialize)]
struct ConfigurationJson {
    realms: Vec<RealmJson>,
    register_threshold: usize,
    recover_threshold: usize,
    #[serde(default)]
    pin_hashing_mode: Option<String>,
}

fn hex<const N: usize>(text: &str) -> Result<[u8; N]> {
    let text = text.trim();
    if !text.is_ascii() || text.len() != N * 2 {
        return Err(Error::Configuration(format!("expected {N} hex bytes")));
    }
    let mut out = [0u8; N];
    for (index, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[index * 2..index * 2 + 2], 16)
            .map_err(|_| Error::Configuration("bad hex".to_owned()))?;
    }
    Ok(out)
}

impl Configuration {
    pub fn from_x(key_store_json: &str, tokens: &HashMap<String, String>) -> Result<Configuration> {
        let parsed: ConfigurationJson = serde_json::from_str(key_store_json)
            .map_err(|error| Error::Configuration(error.to_string()))?;
        let mut realms = parsed
            .realms
            .into_iter()
            .map(|realm| {
                let id = hex::<REALM_ID_LENGTH>(&realm.id)?;
                let token = tokens
                    .iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case(&realm.id))
                    .map(|(_, token)| token.clone())
                    .ok_or_else(|| {
                        Error::Configuration(format!("no token for realm {}", realm.id))
                    })?;
                let address = if realm.address.ends_with('/') {
                    realm.address
                } else {
                    format!("{}/", realm.address)
                };
                Ok(Realm {
                    id,
                    address,
                    public_key: realm
                        .public_key
                        .as_deref()
                        .map(hex::<PUBLIC_KEY_LENGTH>)
                        .transpose()?,
                    token,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        realms.sort_by_key(|realm| realm.id);
        if realms.is_empty()
            || parsed.recover_threshold == 0
            || parsed.recover_threshold > realms.len()
        {
            return Err(Error::Configuration("bad realm thresholds".to_owned()));
        }
        Ok(Configuration {
            realms,
            recover_threshold: parsed.recover_threshold,
            register_threshold: parsed.register_threshold,
            fast_pin_hashing: parsed
                .pin_hashing_mode
                .as_deref()
                .is_some_and(|mode| mode != STANDARD_PIN_HASHING),
        })
    }

    pub(crate) fn share_index(&self, realm: &[u8; REALM_ID_LENGTH]) -> Option<u32> {
        self.realms
            .iter()
            .position(|known| &known.id == realm)
            .and_then(|position| u32::try_from(position + 1).ok())
    }
}

impl std::fmt::Debug for Realm {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Realm")
            .field("address", &self.address)
            .field("hardware", &self.public_key.is_some())
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for Configuration {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Configuration")
            .field("realms", &self.realms)
            .field("recover_threshold", &self.recover_threshold)
            .finish_non_exhaustive()
    }
}
