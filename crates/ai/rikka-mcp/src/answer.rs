use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use rikka_tool::{Image, ImageSource, Media, Reply};

use crate::part::{Body, Contents, Part, pictured};
use crate::protocol::{Annotations, CallToolResult, ContentBlock};

const NOTHING_SAID: &str = "the call came to nothing at all";
const FAILED_SILENTLY: &str = "the server said the call went wrong, and no more";

impl CallToolResult {
    #[must_use]
    pub fn from_answer(answer: Result<Reply, String>) -> CallToolResult {
        let reply = match answer {
            Ok(reply) => reply,
            Err(reason) => return CallToolResult::failed(reason),
        };
        let pictured = !reply.images().is_empty() || !reply.displayed_images().is_empty();
        let mut content = Vec::new();
        if !reply.text().is_empty() || !pictured {
            content.push(ContentBlock::text(reply.text()));
        }
        content.extend(reply.images().iter().map(|image| block(image, None)));
        content.extend(
            reply
                .displayed_images()
                .iter()
                .map(|image| block(image, Some(Annotations::for_user()))),
        );
        CallToolResult {
            content,
            structured_content: None,
            is_error: reply.is_failed().then_some(true),
        }
    }

    pub fn into_reply(self) -> Result<Reply, String> {
        let failed = self.is_failed();
        let mut said = Said::default();
        for block in self.content {
            said.add_block(block);
        }
        if said.is_empty()
            && let Some(structured) = self.structured_content
        {
            said.add(Part::Text(structured.to_string()));
        }

        match (failed, said.is_empty(), said.has_pictures()) {
            (true, true, _) => Err(String::from(FAILED_SILENTLY)),
            (true, false, false) => Err(said.text()),
            (true, false, true) => Ok(said.into_reply().failed()),
            (false, true, _) => Ok(Reply::new(NOTHING_SAID)),
            (false, false, _) => Ok(said.into_reply()),
        }
    }
}

#[must_use]
pub fn contents_reply(contents: impl IntoIterator<Item = Contents>) -> Reply {
    let mut said = Said::default();
    for contents in contents {
        said.add_contents(contents);
    }
    said.into_reply()
}

fn block(image: &Image, annotations: Option<Annotations>) -> ContentBlock {
    match image.source() {
        ImageSource::Inline { media, data } => ContentBlock::Image {
            data: STANDARD.encode(data),
            mime_type: media.mime().to_owned(),
            annotations,
        },
        ImageSource::Url(url) => ContentBlock::ResourceLink {
            uri: url.clone(),
            name: url.clone(),
            description: None,
            mime_type: None,
            annotations,
        },
    }
}

#[derive(Debug, Default)]
struct Said {
    texts: Vec<String>,
    pictures: Vec<Image>,
    displayed: Vec<Image>,
}

impl Said {
    fn add_block(&mut self, block: ContentBlock) {
        if let ContentBlock::Image {
            data,
            mime_type,
            annotations: Some(annotations),
        } = &block
            && annotations.is_only_for_user()
            && let Some(Part::Picture { media, data }) = pictured(data, mime_type)
        {
            self.displayed.push(Image::inline(media, data));
            return;
        }
        self.add(Part::from_block(block));
    }

    fn add(&mut self, part: Part) {
        match part {
            Part::Text(text) => self.texts.push(text),
            Part::Picture { media, data } => self.pictures.push(Image::inline(media, data)),
            Part::Contents(contents) => self.add_contents(contents),
        }
    }

    fn add_contents(&mut self, contents: Contents) {
        let media = contents.mime().and_then(Media::from_mime);
        let uri = contents.uri().to_owned();
        let kind = contents.mime().unwrap_or("data").to_owned();
        match contents.into_body() {
            Body::Text(text) => self.texts.push(format!("{uri}:\n{text}")),
            Body::Bytes(bytes) => match media.filter(|media| media.is_picture()) {
                Some(media) => {
                    self.texts.push(format!("{uri}: the picture below"));
                    self.pictures.push(Image::inline(media, bytes));
                }
                None => self.texts.push(format!(
                    "[{uri}: {} bytes of {kind}, which cannot be read here]",
                    bytes.len()
                )),
            },
        }
    }

    fn text(&self) -> String {
        self.texts.join("\n")
    }

    fn has_pictures(&self) -> bool {
        !self.pictures.is_empty() || !self.displayed.is_empty()
    }

    fn is_empty(&self) -> bool {
        self.texts.iter().all(String::is_empty) && !self.has_pictures()
    }

    fn into_reply(self) -> Reply {
        let text = self.text();
        let shown = self
            .pictures
            .into_iter()
            .fold(Reply::new(text), Reply::image);
        self.displayed.into_iter().fold(shown, Reply::display)
    }
}
