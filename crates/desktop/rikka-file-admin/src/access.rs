use std::io;
use std::path::Path;

use rikka_encoding::Encoding;
use rikka_text_file::{Format, Stamp, TextFile};

use crate::admin::Admin;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Access {
    #[default]
    User,
    Admin,
}

impl Access {
    pub fn read_text(
        self,
        path: &Path,
        declared: Option<&'static Encoding>,
    ) -> io::Result<TextFile> {
        match (self, declared) {
            (Self::User, Some(encoding)) => TextFile::read_as(path, encoding),
            (Self::User, None) => TextFile::read(path),
            (Self::Admin, declared) => Admin::open()?.read_text(path, declared),
        }
    }

    pub fn write_text(
        self,
        path: &Path,
        text: &str,
        format: Format,
    ) -> rikka_text_file::Result<Stamp> {
        match self {
            Self::User => TextFile::write(path, text, format),
            Self::Admin => {
                let bytes = format.encode(text)?;
                Ok(Admin::open()
                    .map_err(io::Error::from)?
                    .write_text(path, &bytes)?)
            }
        }
    }
}
