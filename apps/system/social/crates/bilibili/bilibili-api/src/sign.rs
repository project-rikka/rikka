use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, KeyInit, Mac};
use md5::{Digest, Md5};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use rand::RngExt;
use rand::rngs::SysRng;
use rsa::pkcs8::DecodePublicKey;
use rsa::{Oaep, PublicKey};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use crate::error::{Error, Result};

const COMPONENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');
const MIXIN: [usize; 32] = [
    46, 47, 18, 2, 53, 8, 23, 32, 15, 50, 10, 31, 58, 3, 45, 35, 27, 43, 5, 49, 33, 9, 42, 19, 29,
    28, 14, 39, 12, 38, 41, 13,
];
const FILTERED: [char; 5] = ['!', '\'', '(', ')', '*'];
const TICKET_KEY: &[u8] = b"XgwSnGZ1p";
const REFRESH_KEY: &str = "-----BEGIN PUBLIC KEY-----
MIGfMA0GCSqGSIb3DQEBAQUAA4GNADCBiQKBgQDLgd2OAkcGVtoE3ThUREbio0Eg
Uc/prcajMKXvkCKFCWhJYJcLkcM2DKKcSeFpD/j6Boy538YXnR6VhcuUJOhH2x71
nzPjfdTcqMz7djHum0qSZA0AyCBDABUqCrfNgCiJ00Ra7GmRj+YCK1NJEuewlb40
JNrRuoEUXpabUzGB8QIDAQAB
-----END PUBLIC KEY-----";

pub const APP_KEY: &str = "dfca71928277209b";
const APP_SECRET: &str = "b5475a8825547a4fc26c7d518eaaa02e";

#[must_use]
pub fn encode_component(text: &str) -> String {
    utf8_percent_encode(text, COMPONENT).to_string()
}

#[must_use]
pub fn query_string(params: &[(String, String)]) -> String {
    params
        .iter()
        .map(|(name, value)| format!("{}={}", encode_component(name), encode_component(value)))
        .collect::<Vec<_>>()
        .join("&")
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WbiKeys {
    mixin: String,
}

impl WbiKeys {
    #[must_use]
    pub fn from_urls(img: &str, sub: &str) -> Option<WbiKeys> {
        WbiKeys::from_keys(&stem(img)?, &stem(sub)?)
    }

    #[must_use]
    pub fn from_keys(img: &str, sub: &str) -> Option<WbiKeys> {
        let joined: Vec<char> = format!("{img}{sub}").chars().collect();
        if joined.len() < 64 {
            return None;
        }
        Some(WbiKeys {
            mixin: MIXIN.iter().map(|at| joined[*at]).collect(),
        })
    }

    #[must_use]
    pub fn mixin(&self) -> &str {
        &self.mixin
    }

    #[must_use]
    pub fn sign(&self, params: &[(String, String)], now: u64) -> Vec<(String, String)> {
        let mut signed: Vec<(String, String)> = params
            .iter()
            .filter(|(name, _)| name != "w_rid" && name != "wts")
            .map(|(name, value)| (name.clone(), value.replace(FILTERED, "")))
            .collect();
        signed.push(("wts".to_owned(), now.to_string()));
        signed.sort_by(|a, b| a.0.cmp(&b.0));
        let digest = Md5::digest(format!("{}{}", query_string(&signed), self.mixin).as_bytes());
        signed.push(("w_rid".to_owned(), rikka_types::hex::encode(digest)));
        signed
    }
}

fn stem(url: &str) -> Option<String> {
    let name = url.rsplit('/').next()?;
    let stem = name.split('.').next()?;
    (!stem.is_empty()).then(|| stem.to_owned())
}

#[must_use]
pub fn app_sign(params: &[(String, String)], now: u64) -> Vec<(String, String)> {
    let mut signed: Vec<(String, String)> = params
        .iter()
        .filter(|(name, _)| name != "sign" && name != "appkey" && name != "ts")
        .cloned()
        .collect();
    signed.push(("appkey".to_owned(), APP_KEY.to_owned()));
    signed.push(("ts".to_owned(), now.to_string()));
    signed.sort_by(|a, b| a.0.cmp(&b.0));
    let digest = Md5::digest(format!("{}{APP_SECRET}", query_string(&signed)).as_bytes());
    signed.push(("sign".to_owned(), rikka_types::hex::encode(digest)));
    signed
}

#[must_use]
pub fn ticket_sign(now: u64) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(TICKET_KEY).expect("HMAC takes any key length");
    mac.update(format!("ts{now}").as_bytes());
    rikka_types::hex::encode(mac.finalize().into_bytes())
}

pub fn correspond_path(now_ms: u64) -> Result<String> {
    let key = PublicKey::from_public_key_pem(REFRESH_KEY).map_err(Error::unreadable)?;
    let sealed = key
        .encrypt(
            &mut SysRng,
            Oaep::<rsa::sha2::Sha256>::new(),
            format!("refresh_{now_ms}").as_bytes(),
        )
        .map_err(Error::unreadable)?;
    Ok(rikka_types::hex::encode(sealed))
}

#[must_use]
pub fn random_image_text(least: usize, most: usize) -> String {
    let mut random = rand::rng();
    let length = random.random_range(least..=most);
    let bytes: Vec<u8> = (0..length).map(|_| random.random()).collect();
    let encoded = STANDARD.encode(bytes);
    encoded[..encoded.len().saturating_sub(2)].to_owned()
}

#[must_use]
pub fn risk_params() -> Vec<(String, String)> {
    vec![
        ("dm_img_list".to_owned(), "[]".to_owned()),
        ("dm_img_str".to_owned(), random_image_text(16, 64)),
        ("dm_cover_img_str".to_owned(), random_image_text(32, 128)),
        (
            "dm_img_inter".to_owned(),
            r#"{"ds":[],"wh":[0,0,0],"of":[0,0,0]}"#.to_owned(),
        ),
    ]
}

#[must_use]
pub fn device_uuid(now_ms: u64) -> String {
    let mut random = rand::rng();
    let hex = |count: usize, random: &mut rand::rngs::ThreadRng| -> String {
        (0..count)
            .map(|_| char::from_digit(random.random_range(0..16), 16).unwrap_or('0'))
            .collect::<String>()
            .to_uppercase()
    };
    format!(
        "{}-{}-{}-{}-{}{:05}infoc",
        hex(8, &mut random),
        hex(4, &mut random),
        hex(4, &mut random),
        hex(4, &mut random),
        hex(12, &mut random),
        now_ms % 100_000
    )
}

#[must_use]
pub fn uuid_v4() -> String {
    let mut bytes: [u8; 16] = rand::rng().random();
    bytes[6] = (bytes[6] & 0x0F) | 0x40;
    bytes[8] = (bytes[8] & 0x3F) | 0x80;
    let hex = rikka_types::hex::encode(bytes);
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}
