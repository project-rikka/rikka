use std::str::FromStr as _;

use zbus::Message;
use zbus::message::{Builder, NATIVE_ENDIAN_SIG};
use zbus::zvariant::Signature;

const FIELDS_LENGTH_AT: usize = 12;
const FIELDS_AT: usize = 16;
const SIGNATURE_FIELD: u8 = 8;

pub(crate) fn carry(builder: Builder<'_>, from: &Message) -> zbus::Result<Message> {
    if !from.data().fds().is_empty() {
        return Err(zbus::Error::Unsupported);
    }
    if from.primary_header().endian_sig() != NATIVE_ENDIAN_SIG {
        return Err(zbus::Error::Failure(
            "message is not in native byte order".to_owned(),
        ));
    }
    let signature = declared(from)?;
    let body = from.body();
    unsafe { builder.build_raw_body(body.data(), signature, Vec::new()) }
}

fn declared(message: &Message) -> zbus::Result<Signature> {
    let written = written_signature(message.data())
        .ok_or_else(|| zbus::Error::Failure("unreadable message header".to_owned()))?;
    let parsed = Signature::from_str(written).map_err(zbus::zvariant::Error::from)?;
    Ok(match is_one_structure(written) {
        true => Signature::structure([parsed]),
        false => parsed,
    })
}

fn written_signature(bytes: &[u8]) -> Option<&str> {
    let big_endian = match bytes.first()? {
        b'l' => false,
        b'B' => true,
        _ => return None,
    };
    let number_at = |at: usize| -> Option<usize> {
        let raw: [u8; 4] = bytes.get(at..at.checked_add(4)?)?.try_into().ok()?;
        let number = match big_endian {
            true => u32::from_be_bytes(raw),
            false => u32::from_le_bytes(raw),
        };
        usize::try_from(number).ok()
    };
    let end = FIELDS_AT.checked_add(number_at(FIELDS_LENGTH_AT)?)?;
    let mut at = FIELDS_AT;
    while at < end {
        at = aligned(at, 8);
        let code = *bytes.get(at)?;
        let kind_length = usize::from(*bytes.get(at + 1)?);
        let kind = bytes.get(at + 2..at + 2 + kind_length)?;
        at += 2 + kind_length + 1;
        at = match kind {
            b"g" => {
                let length = usize::from(*bytes.get(at)?);
                if code == SIGNATURE_FIELD {
                    return std::str::from_utf8(bytes.get(at + 1..at + 1 + length)?).ok();
                }
                at + 1 + length + 1
            }
            b"s" | b"o" => {
                let start = aligned(at, 4);
                start + 4 + number_at(start)? + 1
            }
            b"u" | b"i" | b"h" | b"b" => aligned(at, 4) + 4,
            b"n" | b"q" => aligned(at, 2) + 2,
            b"x" | b"t" | b"d" => aligned(at, 8) + 8,
            b"y" => at + 1,
            _ => return None,
        };
    }
    Some("")
}

fn is_one_structure(signature: &str) -> bool {
    if !signature.starts_with('(') {
        return false;
    }
    let mut depth = 0_usize;
    for (index, character) in signature.char_indices() {
        match character {
            '(' => depth += 1,
            ')' => match depth.checked_sub(1) {
                Some(0) => return index + 1 == signature.len(),
                Some(open) => depth = open,
                None => return false,
            },
            _ => {}
        }
    }
    false
}

fn aligned(at: usize, alignment: usize) -> usize {
    at.next_multiple_of(alignment)
}
