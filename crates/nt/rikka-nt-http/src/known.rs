const SHARED: [&str; 20] = [
    "Cache-Control",
    "Connection",
    "Date",
    "Keep-Alive",
    "Pragma",
    "Trailer",
    "Transfer-Encoding",
    "Upgrade",
    "Via",
    "Warning",
    "Allow",
    "Content-Length",
    "Content-Type",
    "Content-Encoding",
    "Content-Language",
    "Content-Location",
    "Content-MD5",
    "Content-Range",
    "Expires",
    "Last-Modified",
];

const OF_REQUESTS: [&str; 21] = [
    "Accept",
    "Accept-Charset",
    "Accept-Encoding",
    "Accept-Language",
    "Authorization",
    "Cookie",
    "Expect",
    "From",
    "Host",
    "If-Match",
    "If-Modified-Since",
    "If-None-Match",
    "If-Range",
    "If-Unmodified-Since",
    "Max-Forwards",
    "Proxy-Authorization",
    "Referer",
    "Range",
    "TE",
    "Translate",
    "User-Agent",
];

const OF_RESPONSES: [&str; 10] = [
    "Accept-Ranges",
    "Age",
    "ETag",
    "Location",
    "Proxy-Authenticate",
    "Retry-After",
    "Server",
    "Set-Cookie",
    "Vary",
    "WWW-Authenticate",
];

/// The number of a header of requests that has one, `HTTP_HEADER_ID`.
#[must_use]
pub fn request_header(name: &[u8]) -> Option<usize> {
    let mut names = SHARED.iter().chain(&OF_REQUESTS);
    names.position(|known| known.as_bytes().eq_ignore_ascii_case(name))
}

/// The name of a header of responses by its number, `HTTP_HEADER_ID`.
#[must_use]
pub fn response_header(number: usize) -> Option<&'static str> {
    SHARED.iter().chain(&OF_RESPONSES).nth(number).copied()
}

/// What a request asks for, numbered as `HTTP_VERB` is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Method(pub u32);

impl Method {
    pub const UNKNOWN: Self = Self(1);
    pub const HEAD: Self = Self(5);

    #[must_use]
    pub fn of(name: &[u8]) -> Self {
        const FIRST: u32 = 3;
        const NAMES: [&str; 17] = [
            "OPTIONS",
            "GET",
            "HEAD",
            "POST",
            "PUT",
            "DELETE",
            "TRACE",
            "CONNECT",
            "TRACK",
            "MOVE",
            "COPY",
            "PROPFIND",
            "PROPPATCH",
            "MKCOL",
            "LOCK",
            "UNLOCK",
            "SEARCH",
        ];
        (FIRST..)
            .zip(NAMES)
            .find(|(_, known)| known.as_bytes() == name)
            .map_or(Self::UNKNOWN, |(number, _)| Self(number))
    }
}
