use std::borrow::Cow;

use rikka_encoding::{Encoding, UTF_8, Unencodable};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    pub encoding: &'static Encoding,
    pub bom: bool,
}

impl Format {
    #[must_use]
    pub fn new(encoding: &'static Encoding, bom: bool) -> Format {
        Format { encoding, bom }
    }

    pub fn encode(self, text: &str) -> Result<Cow<'_, [u8]>, Unencodable> {
        rikka_encoding::encode(text, self.encoding, self.bom)
    }
}

impl Default for Format {
    fn default() -> Format {
        Format::new(UTF_8, false)
    }
}
