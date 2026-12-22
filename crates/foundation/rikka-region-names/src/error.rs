#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("invalid locale `{0}`")]
    InvalidLocale(String),
    #[error("failed to load region names for `{locale}`: {reason}")]
    Data { locale: String, reason: String },
}
