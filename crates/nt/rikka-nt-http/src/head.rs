use crate::known::Method;

/// Why a request is refused before any program sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Fault {
    #[error("the request is malformed")]
    Malformed,
    #[error("the headers are too long")]
    TooLong,
    #[error("the body is encoded in an unknown way")]
    UnknownEncoding,
    #[error("the version of HTTP is unknown")]
    UnknownVersion,
}

impl Fault {
    /// The status the client is told.
    #[must_use]
    pub fn status(self) -> u16 {
        match self {
            Self::Malformed => 400,
            Self::TooLong => 431,
            Self::UnknownEncoding => 501,
            Self::UnknownVersion => 505,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    pub name: Vec<u8>,
    pub value: Vec<u8>,
}

/// How the end of a body is found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Framing {
    Empty,
    Sized(u64),
    Chunked,
}

/// All of a request before its body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Head {
    pub method: Vec<u8>,
    pub target: Vec<u8>,
    pub version: (u16, u16),
    pub headers: Vec<Header>,
}

fn is_token(bytes: &[u8]) -> bool {
    let is_allowed = |byte: &u8| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(byte);
    !bytes.is_empty() && bytes.iter().all(is_allowed)
}

fn version_of(text: &[u8]) -> Result<(u16, u16), Fault> {
    match text {
        b"HTTP/1.1" => Ok((1, 1)),
        b"HTTP/1.0" => Ok((1, 0)),
        text if text.starts_with(b"HTTP/") => Err(Fault::UnknownVersion),
        _ => Err(Fault::Malformed),
    }
}

fn header_of(line: &[u8]) -> Result<Header, Fault> {
    let colon = line.iter().position(|byte| *byte == b':');
    let (name, value) = line.split_at(colon.ok_or(Fault::Malformed)?);
    let value = value[1..].trim_ascii();
    if !is_token(name) || value.iter().any(|byte| matches!(byte, 0 | b'\r')) {
        return Err(Fault::Malformed);
    }
    Ok(Header {
        name: name.to_vec(),
        value: value.to_vec(),
    })
}

impl Head {
    const LONGEST: usize = 64 << 10;

    /// Reads the head at the start of `bytes` and tells how long it is, or
    /// nothing while its end is missing.
    ///
    /// # Errors
    ///
    /// Fails for what is no request.
    pub fn parse(bytes: &[u8]) -> Result<Option<(Self, usize)>, Fault> {
        let mut lines = Vec::new();
        let mut at = 0;
        loop {
            let Some(len) = bytes[at..].iter().position(|byte| *byte == b'\n') else {
                return if bytes.len() > Self::LONGEST {
                    Err(Fault::TooLong)
                } else {
                    Ok(None)
                };
            };
            let line = &bytes[at..at + len];
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            at += len + 1;
            match (line.is_empty(), lines.is_empty()) {
                (true, true) => {}
                (true, false) => break,
                (false, _) => lines.push(line),
            }
        }
        if at > Self::LONGEST {
            return Err(Fault::TooLong);
        }
        let mut words = lines[0].split(|byte| *byte == b' ');
        let (Some(method), Some(target), Some(version), None) =
            (words.next(), words.next(), words.next(), words.next())
        else {
            return Err(Fault::Malformed);
        };
        let version = version_of(version)?;
        if !is_token(method) || target.is_empty() || !target.iter().all(u8::is_ascii_graphic) {
            return Err(Fault::Malformed);
        }
        let headers = lines[1..].iter().map(|line| header_of(line));
        let head = Self {
            method: method.to_vec(),
            target: target.to_vec(),
            version,
            headers: headers.collect::<Result<_, _>>()?,
        };
        let hosts = head.values("Host").count();
        if hosts > 1 || hosts == 0 && version == (1, 1) {
            return Err(Fault::Malformed);
        }
        Ok(Some((head, at)))
    }

    /// The values of all headers of a name.
    pub fn values<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a [u8]> {
        self.headers
            .iter()
            .filter(move |header| header.name.eq_ignore_ascii_case(name.as_bytes()))
            .map(|header| header.value.as_slice())
    }

    /// Whether one of the words of a header that lists some is `word`.
    #[must_use]
    pub fn lists(&self, name: &str, word: &str) -> bool {
        self.values(name)
            .flat_map(|value| value.split(|byte| *byte == b','))
            .any(|listed| listed.trim_ascii().eq_ignore_ascii_case(word.as_bytes()))
    }

    #[must_use]
    pub fn method(&self) -> Method {
        Method::of(&self.method)
    }

    /// How the body that follows ends.
    ///
    /// # Errors
    ///
    /// Fails when that is not clear, as requests could be smuggled then.
    pub fn framing(&self) -> Result<Framing, Fault> {
        let mut lens = self.values("Content-Length");
        if let Some(encoding) = self.values("Transfer-Encoding").next() {
            return match (lens.next(), self.version) {
                (None, (1, 1)) if encoding.eq_ignore_ascii_case(b"chunked") => Ok(Framing::Chunked),
                (None, (1, 1)) => Err(Fault::UnknownEncoding),
                _ => Err(Fault::Malformed),
            };
        }
        let Some(len) = lens.next() else {
            return Ok(Framing::Empty);
        };
        if lens.any(|other| other != len) || !len.iter().all(u8::is_ascii_digit) {
            return Err(Fault::Malformed);
        }
        let len = str::from_utf8(len).ok().and_then(|len| len.parse().ok());
        match len.ok_or(Fault::Malformed)? {
            0 => Ok(Framing::Empty),
            len => Ok(Framing::Sized(len)),
        }
    }

    /// Whether the client wants to send more requests after this one.
    #[must_use]
    pub fn stays_connected(&self) -> bool {
        match self.version {
            (1, 0) => self.lists("Connection", "keep-alive"),
            _ => !self.lists("Connection", "close"),
        }
    }

    /// Whether the client sends the body only once it is asked to.
    #[must_use]
    pub fn awaits_go_ahead(&self) -> bool {
        self.version == (1, 1) && self.lists("Expect", "100-continue")
    }
}
