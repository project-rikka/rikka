use rikka_net::{Response, StatusCode};

const CHALLENGE_HEADERS: [&str; 2] = ["cf-mitigated", "x-amzn-waf-action"];
const CHALLENGE_WORDS: [&str; 6] = [
    "just a moment",
    "captcha",
    "are you a robot",
    "are you human",
    "enable javascript and cookies",
    "unusual traffic",
];
const LOOKED_AT: usize = 16 * 1024;

pub(super) async fn stands(response: &mut Response) -> bool {
    if CHALLENGE_HEADERS
        .iter()
        .any(|name| response.headers().contains_key(*name))
    {
        return true;
    }
    if !matches!(
        response.status(),
        StatusCode::UNAUTHORIZED
            | StatusCode::FORBIDDEN
            | StatusCode::TOO_MANY_REQUESTS
            | StatusCode::SERVICE_UNAVAILABLE
    ) {
        return false;
    }
    let mut start = Vec::new();
    while start.len() < LOOKED_AT
        && let Ok(Some(chunk)) = response.chunk().await
    {
        start.extend_from_slice(&chunk);
    }
    start.truncate(LOOKED_AT);
    let text = String::from_utf8_lossy(&start).to_ascii_lowercase();
    CHALLENGE_WORDS.iter().any(|words| text.contains(words))
}
