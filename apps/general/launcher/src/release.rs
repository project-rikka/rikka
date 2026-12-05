const VERSION: &str = env!("RIKKA_VERSION");

const DEVELOPMENT: &str = "development";

#[cfg(windows)]
pub(crate) fn running() -> Option<launcher_release::Version> {
    VERSION.parse().ok()
}

pub(crate) fn label() -> &'static str {
    match VERSION.is_empty() {
        true => DEVELOPMENT,
        false => VERSION,
    }
}
