use std::sync::LazyLock;

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use rikka_html::{Document, Selector};
use sha2::{Digest, Sha256};

pub const HOME_URL: &str = "https://x.com/home";
pub const ROOT_URL: &str = "https://x.com/";

const KEYWORD: &str = "obfiowerehiring";
const ADDITIONAL_NUMBER: u8 = 3;
const EPOCH_SECONDS: u64 = 1_682_924_400;
const TOTAL_TIME: f64 = 4096.0;
const FRAME_COUNT: usize = 4;
const ROW_COUNT: usize = 16;

static KEY_INDEX: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"\(\w\[(\d{1,2})\],\s*16\)").expect("valid key index pattern")
});
static ENTRY: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r#"["'](https://abs\.twimg\.com/[^"']+/entry-client[\w-]*\.js)["']"#)
        .expect("valid entry pattern")
});
static IMPORT: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r#"from\s*["'`]([./\w-]+\.js)["'`]"#).expect("valid import pattern")
});
static SIGN_IMPORT: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(
        r#"import\(\s*["'`]([./\w-]+\.js)["'`]\s*\)\.then\(\s*\(?(\w+)\)?\s*=>\s*(\w+)\.default\(\)\s*\)"#,
    )
    .expect("valid sign import pattern")
});

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SourceError {
    #[error("the page has no site verification key")]
    NoKey,
    #[error("the site verification key is not base64")]
    BadKey,
    #[error("the page has no loading animation frames")]
    NoFrames,
    #[error("the sign module names no key byte indices")]
    NoIndices,
    #[error("the page names no entry script")]
    NoEntry,
    #[error("no module imports the sign module")]
    NoSignModule,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Transaction {
    key: Vec<u8>,
    animation: String,
}

impl std::fmt::Debug for Transaction {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Transaction")
            .finish_non_exhaustive()
    }
}

impl Transaction {
    pub fn from_sources(home: &str, sign_module: &str) -> Result<Transaction, SourceError> {
        let document = Document::parse(home);
        let key = site_key(&document)?;
        let (row_index, byte_indices) = key_indices(sign_module)?;
        let frames = frames(&document, &key)?;
        let row = key
            .get(row_index)
            .map(|byte| usize::from(*byte) % ROW_COUNT)
            .and_then(|row| frames.get(row))
            .ok_or(SourceError::NoFrames)?;
        let product: u64 = byte_indices
            .iter()
            .map(|index| key.get(*index).map_or(0, |byte| u64::from(*byte) % 16))
            .product();
        let frame_time = js_round(product as f64 / 10.0) * 10.0;
        let animation = animate(row, frame_time / TOTAL_TIME);
        Ok(Transaction { key, animation })
    }

    #[must_use]
    pub fn id(&self, method: &str, path: &str, now_millis: u64, random: u8) -> String {
        let time = (now_millis / 1000).saturating_sub(EPOCH_SECONDS) as u32;
        let hash = Sha256::digest(format!(
            "{}!{path}!{time}{KEYWORD}{}",
            method.to_ascii_uppercase(),
            self.animation
        ));
        let mut bytes = Vec::with_capacity(self.key.len() + 4 + 16 + 2);
        bytes.push(random);
        bytes.extend(
            self.key
                .iter()
                .chain(time.to_le_bytes().iter())
                .chain(hash[..16].iter())
                .chain(std::iter::once(&ADDITIONAL_NUMBER))
                .map(|byte| byte ^ random),
        );
        STANDARD_NO_PAD.encode(bytes)
    }
}

fn site_key(document: &Document) -> Result<Vec<u8>, SourceError> {
    let selector: Selector = "meta[name=twitter-site-verification]"
        .parse()
        .map_err(|_| SourceError::NoKey)?;
    let content = document
        .select(&selector)
        .find_map(|meta| meta.attribute("content"))
        .ok_or(SourceError::NoKey)?;
    STANDARD
        .decode(content.as_bytes())
        .map_err(|_| SourceError::BadKey)
}

fn frames(document: &Document, key: &[u8]) -> Result<Vec<Vec<f64>>, SourceError> {
    let frame = key
        .get(5)
        .map(|byte| usize::from(*byte) % FRAME_COUNT)
        .ok_or(SourceError::NoFrames)?;
    let selector: Selector = format!("#loading-x-anim-{frame} path")
        .parse()
        .map_err(|_| SourceError::NoFrames)?;
    let path = document
        .select(&selector)
        .nth(1)
        .and_then(|path| path.attribute("d"))
        .ok_or(SourceError::NoFrames)?;
    let rows: Vec<Vec<f64>> = path
        .get(9..)
        .unwrap_or_default()
        .split('C')
        .map(|segment| {
            segment
                .split(|character: char| !character.is_ascii_digit())
                .filter(|number| !number.is_empty())
                .filter_map(|number| number.parse::<f64>().ok())
                .collect::<Vec<_>>()
        })
        .filter(|row| !row.is_empty())
        .collect();
    if rows.len() < ROW_COUNT || rows.iter().any(|row| row.len() < 11) {
        return Err(SourceError::NoFrames);
    }
    Ok(rows)
}

fn key_indices(sign_module: &str) -> Result<(usize, Vec<usize>), SourceError> {
    let indices: Vec<usize> = KEY_INDEX
        .captures_iter(sign_module)
        .filter_map(|captures| captures.get(1)?.as_str().parse().ok())
        .collect();
    match indices.split_first() {
        Some((row, rest)) if !rest.is_empty() => Ok((*row, rest.to_vec())),
        _ => Err(SourceError::NoIndices),
    }
}

pub fn entry_script(home: &str) -> Result<String, SourceError> {
    ENTRY
        .captures(home)
        .and_then(|captures| captures.get(1))
        .map(|found| found.as_str().to_owned())
        .ok_or(SourceError::NoEntry)
}

pub fn static_imports(base: &str, script: &str) -> Vec<String> {
    IMPORT
        .captures_iter(script)
        .filter_map(|captures| Some(resolve(base, captures.get(1)?.as_str())))
        .collect()
}

pub fn sign_module_import(base: &str, module: &str) -> Option<String> {
    SIGN_IMPORT.captures_iter(module).find_map(|captures| {
        let file = captures.get(1)?.as_str();
        (captures.get(2)?.as_str() == captures.get(3)?.as_str()).then(|| resolve(base, file))
    })
}

fn resolve(base: &str, relative: &str) -> String {
    let directory = base.rfind('/').map_or(base, |slash| &base[..=slash]);
    let mut parts: Vec<&str> = directory.trim_end_matches('/').split('/').collect();
    for piece in relative.split('/') {
        match piece {
            "." | "" => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

fn animate(frames: &[f64], target: f64) -> String {
    let from_color = [frames[0], frames[1], frames[2]];
    let to_color = [frames[3], frames[4], frames[5]];
    let to_rotation = solve(frames[6], 60.0, 360.0, true);
    let curves: Vec<f64> = frames[7..]
        .iter()
        .enumerate()
        .map(|(index, value)| solve(*value, if index % 2 == 1 { -1.0 } else { 0.0 }, 1.0, false))
        .collect();
    let value = cubic(&curves, target);
    let color: Vec<f64> = from_color
        .iter()
        .zip(to_color)
        .map(|(from, to)| (from * (1.0 - value) + to * value).clamp(0.0, 255.0))
        .collect();
    let rotation = to_rotation * value;
    let radians = rotation * std::f64::consts::PI / 180.0;
    let matrix = [radians.cos(), -radians.sin(), radians.sin(), radians.cos()];
    let mut out = String::new();
    for channel in color {
        out.push_str(&format!("{:x}", channel.round() as i64));
    }
    for entry in matrix {
        let rounded = round2(entry).abs();
        let hex = float_to_hex(rounded);
        if hex.starts_with('.') {
            out.push('0');
            out.push_str(&hex.to_ascii_lowercase());
        } else if hex.is_empty() {
            out.push('0');
        } else {
            out.push_str(&hex);
        }
    }
    out.push_str("00");
    out.replace(['.', '-'], "")
}

fn solve(value: f64, min: f64, max: f64, rounding: bool) -> f64 {
    let result = value * (max - min) / 255.0 + min;
    if rounding {
        result.floor()
    } else {
        round2(result)
    }
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn js_round(value: f64) -> f64 {
    let floor = value.floor();
    if value - floor >= 0.5 {
        value.ceil()
    } else {
        floor
    }
}

fn cubic(curves: &[f64], time: f64) -> f64 {
    let at = |a: f64, b: f64, m: f64| {
        3.0 * a * (1.0 - m) * (1.0 - m) * m + 3.0 * b * (1.0 - m) * m * m + m * m * m
    };
    if time <= 0.0 {
        let gradient = if curves[0] > 0.0 {
            curves[1] / curves[0]
        } else if curves[1] == 0.0 && curves[2] > 0.0 {
            curves[3] / curves[2]
        } else {
            0.0
        };
        return gradient * time;
    }
    if time >= 1.0 {
        let gradient = if curves[2] < 1.0 {
            (curves[3] - 1.0) / (curves[2] - 1.0)
        } else if curves[2] == 1.0 && curves[0] < 1.0 {
            (curves[1] - 1.0) / (curves[0] - 1.0)
        } else {
            0.0
        };
        return 1.0 + gradient * (time - 1.0);
    }
    let (mut start, mut end, mut middle) = (0.0, 1.0, 0.0);
    while start < end {
        middle = (start + end) / 2.0;
        let estimate = at(curves[0], curves[2], middle);
        if (time - estimate).abs() < 0.00001 {
            return at(curves[1], curves[3], middle);
        }
        if estimate < time {
            start = middle;
        } else {
            end = middle;
        }
    }
    at(curves[1], curves[3], middle)
}

fn float_to_hex(value: f64) -> String {
    let digit =
        |number: u32| char::from_digit(number, 16).map_or('0', |digit| digit.to_ascii_uppercase());
    let mut whole = Vec::new();
    let fraction = value - value.trunc();
    let mut quotient = value.trunc() as u64;
    let mut current = value.trunc();
    while quotient > 0 {
        quotient = (current / 16.0) as u64;
        let remainder = (current - quotient as f64 * 16.0) as u32;
        whole.insert(0, digit(remainder));
        current = quotient as f64;
    }
    let mut out: String = whole.into_iter().collect();
    if fraction == 0.0 {
        return out;
    }
    out.push('.');
    let mut rest = fraction;
    while rest > 0.0 {
        rest *= 16.0;
        let integer = rest.trunc();
        rest -= integer;
        out.push(digit(integer as u32));
    }
    out
}
