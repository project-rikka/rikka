use std::time::Duration;

use jiff::Timestamp;
use rikka_app::prelude::*;

const TEN_THOUSAND: u64 = 10_000;
const HUNDRED_MILLION: u64 = 100_000_000;

pub(crate) fn count(value: u64) -> String {
    let language = rikka_i18n::current_locale().language().to_owned();
    if !matches!(language.as_str(), "zh" | "ja") {
        return rikka_format::format_count(value);
    }
    match value {
        0..TEN_THOUSAND => value.to_string(),
        TEN_THOUSAND..HUNDRED_MILLION => format!("{:.1}万", value as f64 / TEN_THOUSAND as f64),
        _ => format!("{:.1}亿", value as f64 / HUNDRED_MILLION as f64),
    }
    .replace(".0", "")
}

pub(crate) fn length(duration: Duration) -> String {
    rikka_format::format_duration(duration)
}

pub(crate) fn since(seconds: i64) -> String {
    match Timestamp::from_second(seconds) {
        Ok(at) => social_surface::time::since(at),
        Err(_) => String::new(),
    }
}

pub(crate) fn byline(views: u64, published: Option<i64>) -> String {
    let views = tr!("bilibili.video.views", count = count(views).as_str()).to_string();
    match published {
        Some(at) => format!("{views} · {}", since(at)),
        None => views,
    }
}
