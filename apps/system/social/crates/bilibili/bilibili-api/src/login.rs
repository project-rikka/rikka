use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{Error, Result};
use crate::ids::Mid;
use crate::json::Fields;

const NOT_SCANNED: i64 = 86039;
const SCANNED: i64 = 86090;
const EXPIRED: i64 = 86038;
const SESSION: &str = "SESSDATA";
const CSRF: &str = "bili_jct";
const USER: &str = "DedeUserID";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QrCode {
    pub code: String,
    pub url: String,
}

impl QrCode {
    pub fn from_json(value: &Value) -> Result<QrCode> {
        let code = value.text("auth_code");
        let url = value.text("url");
        if code.is_empty() || url.is_empty() {
            return Err(Error::Unreadable("the sign-in code is missing".to_owned()));
        }
        Ok(QrCode { code, url })
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tokens {
    pub access: String,
    pub refresh: String,
    pub expires_at: u64,
}

impl std::fmt::Debug for Tokens {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Tokens")
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Credentials {
    pub cookies: BTreeMap<String, String>,
    pub tokens: Option<Tokens>,
    pub web_refresh: Option<String>,
}

impl std::fmt::Debug for Credentials {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Credentials")
            .field("cookies", &self.cookies.keys().collect::<Vec<_>>())
            .field("tokens", &self.tokens.is_some())
            .finish_non_exhaustive()
    }
}

impl Credentials {
    pub fn from_cookies(
        cookies: BTreeMap<String, String>,
        web_refresh: Option<String>,
    ) -> Result<Credentials> {
        let credentials = Credentials {
            cookies,
            tokens: None,
            web_refresh,
        };
        credentials.mid().ok_or(Error::SignedOut)?;
        Ok(credentials)
    }

    pub fn from_token_answer(value: &Value, now: u64) -> Result<Credentials> {
        let cookies: BTreeMap<String, String> = value
            .path(&["cookie_info", "cookies"])
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .map(|cookie| (cookie.text("name"), cookie.text("value")))
            .filter(|(name, value)| !name.is_empty() && !value.is_empty())
            .collect();
        let token = match value.get("token_info") {
            Some(info) if info.is_object() => info,
            _ => value,
        };
        let access = token.text("access_token");
        let tokens = (!access.is_empty()).then(|| Tokens {
            access,
            refresh: token.text("refresh_token"),
            expires_at: now + token.number("expires_in"),
        });
        let credentials = Credentials {
            cookies,
            tokens,
            web_refresh: None,
        };
        credentials.mid().ok_or(Error::SignedOut)?;
        Ok(credentials)
    }

    #[must_use]
    pub fn mid(&self) -> Option<Mid> {
        if !self.cookies.contains_key(SESSION) || !self.cookies.contains_key(CSRF) {
            return None;
        }
        self.cookies
            .get(USER)
            .and_then(|mid| mid.parse().ok())
            .filter(|mid| *mid > 0)
            .map(Mid::new)
    }

    #[must_use]
    pub fn csrf(&self) -> Option<&str> {
        self.cookies.get(CSRF).map(String::as_str)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Poll {
    Waiting,
    Scanned,
    Expired,
    Confirmed(Credentials),
}

impl Poll {
    pub fn from_body(body: &Value, now: u64) -> Result<Poll> {
        match body.signed("code") {
            0 => Ok(Poll::Confirmed(Credentials::from_token_answer(
                body.at("data"),
                now,
            )?)),
            NOT_SCANNED => Ok(Poll::Waiting),
            SCANNED => Ok(Poll::Scanned),
            EXPIRED => Ok(Poll::Expired),
            code => Err(Error::from_code(code, &body.text("message"))),
        }
    }
}

#[must_use]
pub fn refresh_csrf(html: &str) -> Option<String> {
    let start = html.find("id=\"1-name\"")?;
    let after = &html[start..];
    let open = after.find('>')? + 1;
    let close = after[open..].find('<')?;
    let token = after[open..open + close].trim();
    (!token.is_empty()).then(|| token.to_owned())
}

#[must_use]
pub fn activation_payload(random: &[u8]) -> String {
    use base64::Engine;
    let mut bytes = random.to_vec();
    bytes.extend_from_slice(&[0, 0, 0, 0, 73, 69, 78, 68]);
    bytes.extend_from_slice(&random[..4.min(random.len())]);
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    let tail = &encoded[encoded.len().saturating_sub(50)..];
    serde_json::json!({
        "3064": 1,
        "39c8": "333.1387.fp.risk",
        "3c43": {
            "adca": "Linux",
            "bfe9": tail,
        },
    })
    .to_string()
}
