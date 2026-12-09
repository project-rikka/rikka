use base64::Engine;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use rikka_tool::Media;

use crate::protocol::{ContentBlock, ResourceContents};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    Text(String),
    Picture { media: Media, data: Vec<u8> },
    Contents(Contents),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contents {
    uri: String,
    mime: Option<String>,
    body: Body,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Body {
    Text(String),
    Bytes(Vec<u8>),
}

impl Part {
    #[must_use]
    pub fn from_block(block: ContentBlock) -> Part {
        match block {
            ContentBlock::Text { text, .. } => Part::Text(text),
            ContentBlock::Image {
                data, mime_type, ..
            } => match pictured(&data, &mime_type) {
                Some(part) => part,
                None => Part::Text(format!(
                    "[a {mime_type} image, which cannot be looked at here]"
                )),
            },
            ContentBlock::Audio { mime_type, .. } => Part::Text(format!(
                "[{mime_type} audio, which cannot be listened to here]"
            )),
            ContentBlock::Resource { resource, .. } => match Contents::from_resource(resource) {
                Ok(contents) => Part::Contents(contents),
                Err(reason) => Part::Text(format!("[{reason}]")),
            },
            ContentBlock::ResourceLink {
                uri,
                name,
                description,
                ..
            } => Part::Text(match description {
                Some(description) => format!("[resource {uri}: {description}]"),
                None => format!("[resource {uri}: {name}]"),
            }),
            ContentBlock::Unknown => {
                Part::Text(String::from("[something this client cannot read]"))
            }
        }
    }
}

impl Contents {
    pub fn from_resource(contents: ResourceContents) -> Result<Contents, String> {
        let ResourceContents {
            uri,
            mime_type,
            text,
            blob,
        } = contents;
        let body = match (text, blob) {
            (Some(text), _) => Body::Text(text),
            (None, Some(blob)) => match decoded(&blob) {
                Some(bytes) => Body::Bytes(bytes),
                None => return Err(format!("{uri} came as bytes that are not base64")),
            },
            (None, None) => return Err(String::from("a resource this client cannot read")),
        };
        Ok(Contents {
            uri,
            mime: mime_type,
            body,
        })
    }

    #[must_use]
    pub fn uri(&self) -> &str {
        &self.uri
    }

    #[must_use]
    pub fn mime(&self) -> Option<&str> {
        self.mime.as_deref()
    }

    #[must_use]
    pub fn body(&self) -> &Body {
        &self.body
    }

    #[must_use]
    pub fn into_body(self) -> Body {
        self.body
    }

    #[must_use]
    pub fn with_text(mut self, text: String) -> Contents {
        self.body = Body::Text(text);
        self
    }
}

pub(crate) fn pictured(data: &str, mime: &str) -> Option<Part> {
    let media = Media::from_mime(mime).filter(|media| media.is_picture())?;
    Some(Part::Picture {
        media,
        data: decoded(data)?,
    })
}

fn decoded(data: &str) -> Option<Vec<u8>> {
    let tight: String = data.split_whitespace().collect();
    STANDARD
        .decode(&tight)
        .or_else(|_| STANDARD_NO_PAD.decode(&tight))
        .ok()
}
