use crate::error::{Error, Result};

const LONGEST: usize = 1024;

pub(crate) fn check(name: &str) -> Result<()> {
    let is_segment = |segment: &str| {
        !matches!(segment, "" | "." | "..")
            && segment
                .bytes()
                .all(|byte| byte.is_ascii_graphic() && !matches!(byte, b'\\' | b':'))
    };
    match name.len() <= LONGEST && name.split('/').all(is_segment) {
        true => Ok(()),
        false => Err(Error::entry(name, "unsafe name")),
    }
}
