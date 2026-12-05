#[derive(Clone, Copy, Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    #[error("not a shell link: the header is missing")]
    NotShortcut,
    #[error("the {what} ends early")]
    Truncated { what: &'static str },
    #[error("the {what} is damaged")]
    Damaged { what: &'static str },
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
