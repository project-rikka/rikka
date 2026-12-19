use jiff::ZonedDateTime;
use md5::{Digest, Md5};
use url::Url;

pub const CLIENT_ID: &str = "MOBrBDS8blbauoSck0ZfDbtuzpyT";
pub const CLIENT_SECRET: &str = "lsACyCD94FhDUtGTXi3QzcFE2uU1hqtDaKeqrdwj";
pub const TOKEN_URL: &str = "https://oauth.secure.pixiv.net/auth/token";
pub const CALLBACK_URL: &str = "https://app-api.pixiv.net/web/v1/users/auth/pixiv/callback";

const LOGIN_URL: &str = "https://app-api.pixiv.net/web/v1/login";
const APP_CALLBACK: &str = "pixiv://account/login";
const HASH_SECRET: &str = "28c1fdd170a5204386cb1313c7077b34f83e4aaf4aa829ce78c231e05b0bae2c";
const TIME_FORMAT: &str = "%Y-%m-%dT%H:%M:%S%:z";

pub const API_USER_AGENT: &str = "PixivIOSApp/8.6.10 (iOS 26.5; iPhone16,2)";
pub const SIGN_IN_USER_AGENT: &str = "PixivAndroidApp/5.0.234 (Android 11; Pixel 5)";
const API_OS: [(&str, &str); 3] = [
    ("app-os", "ios"),
    ("app-os-version", "26.5"),
    ("app-version", "8.6.10"),
];

#[must_use]
pub fn login_url(code_challenge: &str) -> String {
    let mut url = Url::parse(LOGIN_URL).expect("the pixiv login address is valid");
    url.query_pairs_mut()
        .append_pair("code_challenge", code_challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("client", "pixiv-android");
    url.into()
}

#[must_use]
pub fn callback_code(address: &str) -> Option<String> {
    if !address.starts_with(APP_CALLBACK) {
        return None;
    }
    let url = Url::parse(address).ok()?;
    url.query_pairs()
        .find(|(name, _)| name == "code")
        .map(|(_, code)| code.into_owned())
        .filter(|code| !code.is_empty())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientHash {
    pub time: String,
    pub hash: String,
}

impl ClientHash {
    #[must_use]
    pub fn at(now: &ZonedDateTime) -> ClientHash {
        let time = now.strftime(TIME_FORMAT).to_string();
        let digest = Md5::digest(format!("{time}{HASH_SECRET}").as_bytes());
        let hash = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        ClientHash { time, hash }
    }

    #[must_use]
    pub fn headers(&self) -> [(&'static str, String); 2] {
        [
            ("x-client-time", self.time.clone()),
            ("x-client-hash", self.hash.clone()),
        ]
    }
}

#[must_use]
pub fn api_headers(now: &ZonedDateTime, language: &str) -> Vec<(&'static str, String)> {
    let mut headers: Vec<(&'static str, String)> = API_OS
        .iter()
        .map(|(name, value)| (*name, (*value).to_owned()))
        .collect();
    headers.push(("accept-language", language.to_owned()));
    headers.push(("app-accept-language", language.to_owned()));
    headers.extend(ClientHash::at(now).headers());
    headers
}
