//! What the HTTP server of Windows reads of requests, writes of answers and
//! finds by the addresses programs listen at, without any of its structures.

mod answer;
mod chunks;
mod head;
mod known;
mod prefix;
mod url;

pub use answer::{Answer, Written};
pub use chunks::Chunks;
pub use head::{Fault, Framing, Head, Header};
pub use known::{Method, request_header, response_header};
pub use prefix::{Host, Prefix, Rank};
pub use url::Url;
