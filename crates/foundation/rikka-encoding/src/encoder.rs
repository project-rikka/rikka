use std::borrow::Cow;

use encoding_rs::{EncoderResult, Encoding, UTF_8, UTF_16BE, UTF_16LE};

const BYTE_ORDER_MARK: char = '\u{FEFF}';

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Unencodable {
    #[error("{} cannot encode {character:?}", encoding.name())]
    Character {
        encoding: &'static Encoding,
        character: char,
    },
    #[error("{} cannot be written", encoding.name())]
    Encoding { encoding: &'static Encoding },
}

impl Unencodable {
    #[must_use]
    pub fn encoding(self) -> &'static Encoding {
        match self {
            Unencodable::Character { encoding, .. } | Unencodable::Encoding { encoding } => {
                encoding
            }
        }
    }
}

pub fn encode<'text>(
    text: &'text str,
    encoding: &'static Encoding,
    bom: bool,
) -> Result<Cow<'text, [u8]>, Unencodable> {
    if encoding == UTF_16LE {
        return Ok(Cow::Owned(utf16(text, bom, u16::to_le_bytes)));
    }
    if encoding == UTF_16BE {
        return Ok(Cow::Owned(utf16(text, bom, u16::to_be_bytes)));
    }
    if encoding == UTF_8 {
        if !bom {
            return Ok(Cow::Borrowed(text.as_bytes()));
        }
        let mut bytes = String::with_capacity(text.len() + BYTE_ORDER_MARK.len_utf8());
        bytes.push(BYTE_ORDER_MARK);
        bytes.push_str(text);
        return Ok(Cow::Owned(bytes.into_bytes()));
    }
    if encoding.output_encoding() != encoding {
        return Err(Unencodable::Encoding { encoding });
    }
    legacy(text, encoding).map(Cow::Owned)
}

fn utf16(text: &str, bom: bool, unit: fn(u16) -> [u8; 2]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity((text.len() + 1) * 2);
    let mark = bom.then_some(BYTE_ORDER_MARK as u16);
    for code in mark.into_iter().chain(text.encode_utf16()) {
        bytes.extend_from_slice(&unit(code));
    }
    bytes
}

fn legacy(text: &str, encoding: &'static Encoding) -> Result<Vec<u8>, Unencodable> {
    let mut encoder = encoding.new_encoder();
    let mut bytes = Vec::new();
    let mut rest = text;
    loop {
        let wanted = encoder
            .max_buffer_length_from_utf8_without_replacement(rest.len())
            .unwrap_or(rest.len());
        bytes.reserve(wanted);
        let (result, read) =
            encoder.encode_from_utf8_to_vec_without_replacement(rest, &mut bytes, true);
        rest = &rest[read..];
        match result {
            EncoderResult::InputEmpty => return Ok(bytes),
            EncoderResult::OutputFull => {}
            EncoderResult::Unmappable(character) => {
                return Err(Unencodable::Character {
                    encoding,
                    character,
                });
            }
        }
    }
}
