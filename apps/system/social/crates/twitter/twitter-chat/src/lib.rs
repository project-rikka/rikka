mod contents;
mod crypto;
mod error;
mod events;
mod files;
mod history;
mod keys;
mod thrift;

pub use contents::{Attachment, Contents, Entry, MediaAttachment, MediaType, ReplyPreview};
pub use crypto::{attachment_key, message_key, open, seal};
pub use error::{Error, Result};
pub use events::{
    Detail, Event, GroupChange, KeyChange as KeyChangeEvent, MessageCreate, ParticipantKey,
    Signature, decode_base64, decode_event, decode_event_base64, encode_base64,
};
pub use files::decrypt_file;
pub use history::{Body, Message, Reaction, Thread, compare_sequences};
pub use keys::{
    Identity, KeyChange, Keys, Opened, Outgoing, Recipient, SignedAction, WrappedKey,
    canonical_conversation, message_payload, new_message_id,
};
