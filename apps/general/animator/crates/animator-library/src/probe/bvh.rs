use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::str::FromStr;

use crate::details::{Details, MotionDetails};

use super::fault::{Fault, Probed};

const HEAD: u64 = 1 << 20;
const BOM: &[u8] = b"\xEF\xBB\xBF";
const FALLBACK_FRAME_TIME: f64 = 1.0 / 30.0;
const MALFORMED: Fault = Fault::Malformed("BVH");

pub(super) fn read(path: &Path) -> Probed<Details> {
    let mut head = Vec::new();
    File::open(path)?.take(HEAD).read_to_end(&mut head)?;
    let text = head.strip_prefix(BOM).unwrap_or(&head);
    let mut words = text
        .split(u8::is_ascii_whitespace)
        .filter(|word| !word.is_empty());
    if !words.next().is_some_and(|word| is(word, "HIERARCHY")) {
        return Err(Fault::Foreign("BVH"));
    }
    let mut joints = 0_u32;
    loop {
        let word = words.next().ok_or(Fault::Truncated)?;
        if is(word, "ROOT") || is(word, "JOINT") {
            joints += 1;
        } else if is(word, "MOTION") {
            break;
        }
    }
    label(&mut words, "Frames")?;
    let frames: u32 = value(words.next())?;
    if !words.next().is_some_and(|word| is(word, "Frame")) {
        return Err(MALFORMED);
    }
    label(&mut words, "Time")?;
    let frame_time: f64 = value(words.next())?;
    let frame_time = match (frame_time.is_finite() && frame_time > 0.0, frames > 1) {
        (true, _) => frame_time,
        (false, false) => FALLBACK_FRAME_TIME,
        (false, true) => return Err(MALFORMED),
    };
    Ok(Details::Motion(Box::new(MotionDetails {
        seconds: (f64::from(frames) * frame_time) as f32,
        frames: Some(frames),
        body: joints > 0 && frames > 0,
        ..MotionDetails::default()
    })))
}

fn is(word: &[u8], expected: &str) -> bool {
    word.eq_ignore_ascii_case(expected.as_bytes())
}

fn label<'a>(words: &mut impl Iterator<Item = &'a [u8]>, name: &str) -> Probed<()> {
    let word = words.next().ok_or(Fault::Truncated)?;
    match word.strip_suffix(b":") {
        Some(stem) if is(stem, name) => Ok(()),
        None if is(word, name) && words.next() == Some(b":".as_slice()) => Ok(()),
        _ => Err(MALFORMED),
    }
}

fn value<T: FromStr>(word: Option<&[u8]>) -> Probed<T> {
    let word = word.ok_or(Fault::Truncated)?;
    std::str::from_utf8(word)
        .ok()
        .and_then(|word| word.parse().ok())
        .ok_or(MALFORMED)
}
