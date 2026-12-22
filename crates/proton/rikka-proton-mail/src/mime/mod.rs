mod address_list;
mod content;
mod decryptor;
mod encoded_words;
mod headers;
mod message;
mod mime_type;
mod parameters;
pub(crate) mod parser;
mod part;
pub(crate) mod transfer;
mod writer;

pub(crate) use content::part_signature;
pub use content::{MimeContent, MimeFile};
pub(crate) use decryptor::{MimeDecryptor, Secret};
pub use headers::{HeaderField, Headers};
pub use message::MimeMessage;
pub use mime_type::{MULTIPART_MIXED, MimeType, TEXT_HTML, TEXT_PLAIN};
pub use parameters::{ContentDisposition, ContentType, Parameters};
pub use part::{MimePart, Multipart, PartBody};
pub(crate) use rikka_proton_contentline::decode_charset;
pub(crate) use writer::{AttachmentFile, OutgoingFile, mime_body};

pub(crate) fn html_to_text(html: &str) -> String {
    rikka_html::Document::parse(html).to_text()
}
