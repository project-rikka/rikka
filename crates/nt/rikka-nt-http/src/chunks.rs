use crate::head::Fault;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Size,
    Bytes(u64),
    AfterBytes,
    Trailer,
    Over,
}

/// Takes the chunks of a body apart as they arrive.
#[derive(Debug)]
pub struct Chunks(Stage);

impl Default for Chunks {
    fn default() -> Self {
        Self(Stage::Size)
    }
}

fn size_of(line: &[u8]) -> Result<u64, Fault> {
    let size = line.split(|byte| *byte == b';').next().unwrap_or_default();
    let size = size.trim_ascii();
    if size.is_empty() || !size.iter().all(u8::is_ascii_hexdigit) {
        return Err(Fault::Malformed);
    }
    let size = str::from_utf8(size).map_err(|_| Fault::Malformed)?;
    u64::from_str_radix(size, 16).map_err(|_| Fault::Malformed)
}

impl Chunks {
    const LONGEST_LINE: usize = 8 << 10;

    /// Whether the last chunk was taken.
    #[must_use]
    pub fn are_over(&self) -> bool {
        self.0 == Stage::Over
    }

    /// Adds what `bytes` hold of the body to `body`, and tells how many of them
    /// are done with.
    ///
    /// # Errors
    ///
    /// Fails for what is no chunk.
    pub fn take(&mut self, bytes: &[u8], body: &mut Vec<u8>) -> Result<usize, Fault> {
        let mut at = 0;
        loop {
            let rest = &bytes[at..];
            if let Stage::Bytes(left) = self.0 {
                let len = rest.len().min(usize::try_from(left).unwrap_or(usize::MAX));
                body.extend_from_slice(&rest[..len]);
                at += len;
                self.0 = match left - len as u64 {
                    0 => Stage::AfterBytes,
                    left => Stage::Bytes(left),
                };
                if len == rest.len() {
                    return Ok(at);
                }
                continue;
            }
            if self.are_over() {
                return Ok(at);
            }
            let Some(len) = rest.iter().position(|byte| *byte == b'\n') else {
                return if rest.len() > Self::LONGEST_LINE {
                    Err(Fault::Malformed)
                } else {
                    Ok(at)
                };
            };
            let line = rest[..len].strip_suffix(b"\r").unwrap_or(&rest[..len]);
            at += len + 1;
            self.0 = match self.0 {
                Stage::Size => match size_of(line)? {
                    0 => Stage::Trailer,
                    size => Stage::Bytes(size),
                },
                Stage::AfterBytes if line.is_empty() => Stage::Size,
                Stage::AfterBytes => return Err(Fault::Malformed),
                _ if line.is_empty() => Stage::Over,
                _ => Stage::Trailer,
            };
        }
    }
}
