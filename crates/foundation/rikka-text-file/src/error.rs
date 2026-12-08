use std::io;

use rikka_encoding::Unencodable;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Unencodable(#[from] Unencodable),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
