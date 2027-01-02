use jiff::Timestamp;
use jiff::fmt::rfc2822::DateTimePrinter;

use crate::head::{Head, Header};
use crate::known::Method;

/// What a program answers before the body.
#[derive(Clone, Debug)]
pub struct Answer {
    pub status: u16,
    pub reason: Vec<u8>,
    pub headers: Vec<Header>,
    /// How long the body is, when all of it is known.
    pub len: Option<u64>,
    /// Whether the program wants the client to leave afterwards.
    pub disconnects: bool,
}

/// An answer as it goes to the client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    pub bytes: Vec<u8>,
    /// Whether the connection ends with the answer.
    pub disconnects: bool,
}

impl Answer {
    /// An answer of the server itself.
    #[must_use]
    pub fn refusal(status: u16) -> Self {
        Self {
            status,
            reason: Vec::new(),
            headers: Vec::new(),
            len: Some(0),
            disconnects: true,
        }
    }

    fn reason(&self) -> &[u8] {
        if !self.reason.is_empty() {
            return &self.reason;
        }
        match self.status {
            200 => b"OK",
            400 => b"Bad Request",
            404 => b"Not Found",
            431 => b"Request Header Fields Too Large",
            501 => b"Not Implemented",
            503 => b"Service Unavailable",
            505 => b"HTTP Version Not Supported",
            _ => b"",
        }
    }

    fn has(&self, name: &str) -> bool {
        let mut names = self.headers.iter().map(|header| &header.name);
        names.any(|known| known.eq_ignore_ascii_case(name.as_bytes()))
    }

    fn says_close(&self) -> bool {
        self.headers.iter().any(|header| {
            header.name.eq_ignore_ascii_case(b"Connection")
                && header.value.eq_ignore_ascii_case(b"close")
        })
    }

    /// Writes the answer to `request`, or to what was no request, with the
    /// headers the program left to the server.
    #[must_use]
    pub fn write(&self, request: Option<&Head>, now: Timestamp) -> Written {
        const PRODUCT: &[u8] = b"Microsoft-HTTPAPI/2.0";
        let has_no_body = matches!(self.status, 100..200 | 204 | 304);
        let is_of_head = request.is_some_and(|request| request.method() == Method::HEAD);
        let has_end = has_no_body || self.has("Content-Length") || self.has("Transfer-Encoding");
        let is_switched = self.status == 101;
        let disconnects = !is_switched
            && (self.disconnects
                || self.says_close()
                || !request.is_some_and(Head::stays_connected)
                || !has_end && !is_of_head && self.len.is_none());
        let mut bytes = format!("HTTP/1.1 {} ", self.status).into_bytes();
        bytes.extend_from_slice(self.reason());
        bytes.extend_from_slice(b"\r\n");
        let mut add = |name: &[u8], value: &[u8]| {
            bytes.extend_from_slice(name);
            bytes.extend_from_slice(b": ");
            bytes.extend_from_slice(value);
            bytes.extend_from_slice(b"\r\n");
        };
        for header in &self.headers {
            if header.name.eq_ignore_ascii_case(b"Server") {
                add(
                    &header.name,
                    &[header.value.as_slice(), b" ", PRODUCT].concat(),
                );
            } else {
                add(&header.name, &header.value);
            }
        }
        if let (false, Some(len)) = (has_end, self.len) {
            add(b"Content-Length", len.to_string().as_bytes());
        }
        if !self.has("Server") {
            add(b"Server", PRODUCT);
        }
        if !self.has("Date")
            && let Ok(now) = DateTimePrinter::new().timestamp_to_rfc9110_string(&now)
        {
            add(b"Date", now.as_bytes());
        }
        if !self.has("Connection") && !is_switched {
            if disconnects {
                add(b"Connection", b"close");
            } else if request.is_some_and(|request| request.version == (1, 0)) {
                add(b"Connection", b"keep-alive");
            }
        }
        bytes.extend_from_slice(b"\r\n");
        Written { bytes, disconnects }
    }
}
