use std::sync::Arc;

use base64::Engine as _;
use base64::alphabet::STANDARD;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use percent_encoding::percent_decode_str;
use rikka_vector::Pixmap;

use crate::document::parse_nested;
use crate::links::linked_bytes;
use crate::resources::Sources;
use crate::tree::PictureContent;

const MAX_NESTING: usize = 3;
const GZIP: [u8; 2] = [0x1F, 0x8B];
const LENIENT: GeneralPurpose = GeneralPurpose::new(
    &STANDARD,
    GeneralPurposeConfig::new()
        .with_decode_padding_mode(DecodePaddingMode::Indifferent)
        .with_decode_allow_trailing_bits(true),
);

pub(crate) fn picture(href: &str, sources: &Sources<'_>) -> Option<PictureContent> {
    let href = href.trim();
    let (bytes, vector_hint) = match href.strip_prefix("data:") {
        Some(data) => {
            let (header, payload) = data.split_once(',')?;
            let bytes = match header.ends_with(";base64") {
                true => base64(payload)?,
                false => percent_decoded(payload),
            };
            (bytes, header.contains("svg"))
        }
        None => {
            if sources.depth > 0 {
                return None;
            }
            let plain = href.strip_prefix("file://").unwrap_or(href);
            let decoded = percent_decoded(plain);
            let path = std::str::from_utf8(&decoded).ok()?;
            let lower = path.to_ascii_lowercase();
            let vector = lower.ends_with(".svg") || lower.ends_with(".svgz");
            (linked_bytes(sources.folder?, path)?, vector)
        }
    };
    let markup = bytes
        .iter()
        .find(|byte| !byte.is_ascii_whitespace())
        .is_some_and(|byte| *byte == b'<');
    if vector_hint || markup || bytes.starts_with(&GZIP) {
        if sources.depth >= MAX_NESTING {
            return None;
        }
        let nested = Sources {
            folder: None,
            depth: sources.depth + 1,
            ..*sources
        };
        return parse_nested(&bytes, &nested)
            .ok()
            .map(|tree| PictureContent::Vector(Arc::new(tree)));
    }
    let bitmap = (sources.decoder?)(&bytes, sources.budget.remaining())?;
    if !sources.budget.spend(bitmap.rgba.len()) {
        return None;
    }
    Pixmap::from_straight(bitmap.width, bitmap.height, bitmap.rgba)
        .ok()
        .map(|pixmap| PictureContent::Raster(Arc::new(pixmap)))
}

fn base64(text: &str) -> Option<Vec<u8>> {
    let mut sextets = Vec::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'=' => break,
            byte if byte.is_ascii_whitespace() => {}
            b'-' => sextets.push(b'+'),
            b'_' => sextets.push(b'/'),
            byte => sextets.push(byte),
        }
    }
    if sextets.len() % 4 == 1 {
        sextets.pop();
    }
    LENIENT.decode(sextets).ok()
}

fn percent_decoded(text: &str) -> Vec<u8> {
    percent_decode_str(text).collect()
}
