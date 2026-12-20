use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::time::{SystemTime, UNIX_EPOCH};

use rikka_sync::Mutex;
use sha1::{Digest, Sha1};

use crate::error::{Error, Result};

pub const PROOF: &[&str] = &["SAPISID", "__Secure-3PAPISID"];
const SECONDS_PER_YEAR: u64 = 31_556_952;

pub type Cookies = BTreeMap<String, String>;

pub type Keeping = Pin<Box<dyn Future<Output = ()> + Send>>;

pub trait Keep: Send + Sync {
    fn keep(&self, cookies: Cookies) -> Keeping;
}

pub struct Jar {
    cookies: Mutex<Cookies>,
    keeper: Box<dyn Keep>,
}

impl Jar {
    pub fn new(cookies: Cookies, keeper: impl Keep + 'static) -> Result<Jar> {
        if !PROOF.iter().any(|name| cookies.contains_key(*name)) {
            return Err(Error::Refused("Google returned no sign-in cookies".into()));
        }
        Ok(Jar {
            cookies: Mutex::new(cookies),
            keeper: Box::new(keeper),
        })
    }

    #[must_use]
    pub fn header(&self) -> String {
        self.cookies
            .lock()
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join("; ")
    }

    #[must_use]
    pub fn authorization(&self, origin: &str) -> Option<String> {
        let cookies = self.cookies.lock();
        let secret = PROOF.iter().find_map(|name| cookies.get(*name))?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        Some(format!("SAPISIDHASH {}", hash(now, secret, origin)))
    }

    pub async fn absorb(&self, set: &[String]) {
        let this_year = this_year();
        let changed = {
            let mut cookies = self.cookies.lock();
            let mut changed = false;
            for line in set {
                changed |= match parse(line, this_year) {
                    Some(Set::Keep(name, value)) => {
                        cookies.insert(name, value.clone()).as_ref() != Some(&value)
                    }
                    Some(Set::Drop(name)) => cookies.remove(&name).is_some(),
                    None => false,
                };
            }
            changed.then(|| cookies.clone())
        };
        if let Some(cookies) = changed {
            self.keeper.keep(cookies).await;
        }
    }
}

impl std::fmt::Debug for Jar {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Jar")
            .field("cookies", &self.cookies.lock().len())
            .finish_non_exhaustive()
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Set {
    Keep(String, String),
    Drop(String),
}

fn parse(line: &str, this_year: u64) -> Option<Set> {
    let mut parts = line.split(';').map(str::trim);
    let (name, value) = parts.next()?.split_once('=')?;
    if name.is_empty() {
        return None;
    }
    let expired = parts.any(|attribute| {
        let (key, setting) = attribute.split_once('=').unwrap_or((attribute, ""));
        match key.to_ascii_lowercase().as_str() {
            "max-age" => setting.trim().parse::<i64>().is_ok_and(|age| age <= 0),
            "expires" => year(setting).is_some_and(|year| year < this_year),
            _ => false,
        }
    });
    Some(match expired {
        true => Set::Drop(name.to_owned()),
        false => Set::Keep(name.to_owned(), value.to_owned()),
    })
}

fn year(date: &str) -> Option<u64> {
    date.split(|character: char| !character.is_ascii_digit())
        .find(|token| token.len() == 4)
        .and_then(|token| token.parse().ok())
}

fn this_year() -> u64 {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    1970 + seconds / SECONDS_PER_YEAR
}

fn hash(now: u64, secret: &str, origin: &str) -> String {
    let digest = Sha1::digest(format!("{now} {secret} {origin}").as_bytes());
    let hex = rikka_types::hex::encode(digest);
    format!("{now}_{hex}")
}
