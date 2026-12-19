use serde_json::Value;

use crate::error::{Error, Result};
use crate::ids::{IllustId, NovelId, SeriesId};
use crate::model::SeriesRef;

const OBJECT_MARK: &str = "Object.defineProperty(window, 'pixiv'";
const VALUE_MARK: &str = "value:";
const NEW_PAGE: &str = "[newpage]";
const UPLOADED_SIZES: [&str; 5] = ["1200x1200", "original", "480mw", "240mw", "128x128"];
const ARTWORK_SIZES: [&str; 5] = ["medium", "large", "original", "small", "url"];

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Inline {
    Text(String),
    Ruby { base: String, reading: String },
    Link { text: String, url: String },
    Jump(u32),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Picture {
    Uploaded {
        id: u64,
        url: Option<String>,
    },
    Artwork {
        illust: IllustId,
        page: u32,
        url: Option<String>,
    },
}

impl Picture {
    #[must_use]
    pub fn url(&self) -> Option<&str> {
        match self {
            Picture::Uploaded { url, .. } | Picture::Artwork { url, .. } => url.as_deref(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Block {
    Line(Vec<Inline>),
    Blank,
    Chapter(String),
    Picture(Picture),
    Jump(u32),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct NovelPage {
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Neighbour {
    pub id: NovelId,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NovelText {
    pub id: NovelId,
    pub title: String,
    pub pages: Vec<NovelPage>,
    pub series: Option<SeriesRef>,
    pub previous: Option<Neighbour>,
    pub next: Option<Neighbour>,
    pub marker: Option<u32>,
}

impl NovelText {
    pub fn from_html(html: &str) -> Result<NovelText> {
        let object = pixiv_object(html)?;
        let novel = object
            .get("novel")
            .ok_or_else(|| Error::Unreadable("the novel page has no novel".to_owned()))?;
        let id = number(novel.get("id"))
            .map(NovelId::new)
            .ok_or_else(|| Error::Unreadable("the novel page names no novel".to_owned()))?;
        let text = novel
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let pictures = Pictures {
            uploaded: novel.get("images"),
            artworks: novel.get("illusts"),
        };
        let navigation = novel.get("seriesNavigation");
        Ok(NovelText {
            id,
            title: string(novel.get("title")),
            pages: pages(text, &pictures),
            series: number(novel.get("seriesId")).map(|series| SeriesRef {
                id: SeriesId::new(series),
                title: string(novel.get("seriesTitle")),
            }),
            previous: navigation.and_then(|navigation| neighbour(navigation.get("prevNovel"))),
            next: navigation.and_then(|navigation| neighbour(navigation.get("nextNovel"))),
            marker: novel
                .get("marker")
                .and_then(|marker| number(marker.get("page")))
                .and_then(|page| u32::try_from(page).ok())
                .filter(|page| *page > 0),
        })
    }

    #[must_use]
    pub fn plain_text(&self) -> String {
        let mut out = String::new();
        for (index, page) in self.pages.iter().enumerate() {
            if index > 0 {
                out.push_str("\n\n");
            }
            for block in &page.blocks {
                match block {
                    Block::Line(inlines) => {
                        for inline in inlines {
                            match inline {
                                Inline::Text(text) => out.push_str(text),
                                Inline::Ruby { base, reading } => {
                                    out.push_str(&format!("{base}\u{300a}{reading}\u{300b}"));
                                }
                                Inline::Link { text, url } => {
                                    out.push_str(&format!("{text} ({url})"))
                                }
                                Inline::Jump(_) => {}
                            }
                        }
                    }
                    Block::Blank | Block::Jump(_) => {}
                    Block::Chapter(title) => out.push_str(&format!("\u{3010}{title}\u{3011}")),
                    Block::Picture(picture) => {
                        if let Some(url) = picture.url() {
                            out.push_str(url);
                        }
                    }
                }
                out.push('\n');
            }
        }
        out
    }

    #[must_use]
    pub fn page_of_chapters(&self) -> Vec<(usize, String)> {
        self.pages
            .iter()
            .enumerate()
            .flat_map(|(index, page)| {
                page.blocks.iter().filter_map(move |block| match block {
                    Block::Chapter(title) => Some((index, title.clone())),
                    _ => None,
                })
            })
            .collect()
    }
}

fn number(value: Option<&Value>) -> Option<u64> {
    match value? {
        Value::Number(number) => number.as_u64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

fn string(value: Option<&Value>) -> String {
    value.and_then(Value::as_str).unwrap_or_default().to_owned()
}

fn neighbour(value: Option<&Value>) -> Option<Neighbour> {
    let value = value?;
    Some(Neighbour {
        id: NovelId::new(number(value.get("id"))?),
        title: string(value.get("title")),
    })
}

struct Pictures<'a> {
    uploaded: Option<&'a Value>,
    artworks: Option<&'a Value>,
}

impl Pictures<'_> {
    fn uploaded(&self, id: u64) -> Option<String> {
        let urls = self.uploaded?.get(id.to_string())?.get("urls")?;
        UPLOADED_SIZES
            .iter()
            .find_map(|size| urls.get(*size).and_then(Value::as_str))
            .map(str::to_owned)
    }

    fn artwork(&self, illust: u64, page: u32) -> Option<String> {
        let artworks = self.artworks?;
        let keyed = match page {
            0 => None,
            page => artworks.get(format!("{illust}-{page}")),
        };
        let entry = keyed.or_else(|| artworks.get(illust.to_string()))?;
        let images = entry.get("illust")?.get("images")?;
        ARTWORK_SIZES
            .iter()
            .find_map(|size| images.get(*size).and_then(Value::as_str))
            .map(str::to_owned)
    }
}

fn pages(text: &str, pictures: &Pictures<'_>) -> Vec<NovelPage> {
    let mut pages = vec![NovelPage::default()];
    for raw in text.split('\n') {
        let line = raw.trim_end_matches('\r');
        let trimmed = line.trim();
        let blocks = &mut pages.last_mut().expect("there is always a page").blocks;
        if trimmed == NEW_PAGE {
            pages.push(NovelPage::default());
        } else if trimmed.is_empty() {
            if !blocks.is_empty() {
                blocks.push(Block::Blank);
            }
        } else if let Some(title) = tag(trimmed, "chapter:") {
            blocks.push(Block::Chapter(title.trim().to_owned()));
        } else if let Some(id) =
            tag(trimmed, "uploadedimage:").and_then(|id| id.trim().parse().ok())
        {
            blocks.push(Block::Picture(Picture::Uploaded {
                id,
                url: pictures.uploaded(id),
            }));
        } else if let Some((illust, page)) = tag(trimmed, "pixivimage:").and_then(artwork_reference)
        {
            blocks.push(Block::Picture(Picture::Artwork {
                illust: IllustId::new(illust),
                page,
                url: pictures.artwork(illust, page),
            }));
        } else if let Some(target) = tag(trimmed, "jump:").and_then(|page| page.trim().parse().ok())
        {
            blocks.push(Block::Jump(target));
        } else {
            blocks.push(Block::Line(inlines(
                line.trim_start_matches([' ', '\t', '\u{3000}']),
            )));
        }
    }
    for page in &mut pages {
        while page.blocks.last() == Some(&Block::Blank) {
            page.blocks.pop();
        }
    }
    pages.retain(|page| !page.blocks.is_empty());
    pages
}

fn tag<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    line.strip_prefix('[')?
        .strip_suffix(']')?
        .strip_prefix(name)
        .filter(|rest| !rest.contains(']'))
}

fn artwork_reference(reference: &str) -> Option<(u64, u32)> {
    let mut parts = reference.trim().splitn(2, '-');
    let illust = parts.next()?.parse().ok()?;
    let page = match parts.next() {
        Some(page) => page.parse().ok()?,
        None => 0,
    };
    Some((illust, page))
}

fn inlines(line: &str) -> Vec<Inline> {
    let mut found = Vec::new();
    let mut text = String::new();
    let mut rest = line;
    while !rest.is_empty() {
        let next = [
            rest.find("[[rb:"),
            rest.find("[[jumpuri:"),
            rest.find("[jump:"),
        ]
        .into_iter()
        .flatten()
        .min();
        let Some(at) = next else {
            text.push_str(rest);
            break;
        };
        text.push_str(&rest[..at]);
        let tail = &rest[at..];
        match markup(tail) {
            Some((inline, used)) => {
                if !text.is_empty() {
                    found.push(Inline::Text(std::mem::take(&mut text)));
                }
                found.push(inline);
                rest = &tail[used..];
            }
            None => {
                text.push_str(&tail[..1]);
                rest = &tail[1..];
            }
        }
    }
    if !text.is_empty() {
        found.push(Inline::Text(text));
    }
    found
}

fn markup(tail: &str) -> Option<(Inline, usize)> {
    if let Some(body) = tail.strip_prefix("[jump:") {
        let end = body.find(']')?;
        let page = body[..end].trim().parse().ok()?;
        return Some((Inline::Jump(page), "[jump:".len() + end + 1));
    }
    let (prefix, ruby) = match tail.starts_with("[[rb:") {
        true => ("[[rb:", true),
        false => ("[[jumpuri:", false),
    };
    let body = tail.strip_prefix(prefix)?;
    let end = body.find("]]")?;
    let (left, right) = body[..end].split_once('>')?;
    let (left, right) = (left.trim().to_owned(), right.trim().to_owned());
    if left.is_empty() || right.is_empty() {
        return None;
    }
    let inline = match ruby {
        true => Inline::Ruby {
            base: left,
            reading: right,
        },
        false => Inline::Link {
            text: left,
            url: right,
        },
    };
    Some((inline, prefix.len() + end + 2))
}

fn pixiv_object(html: &str) -> Result<Value> {
    let unreadable = || Error::Unreadable("the novel page holds no readable data".to_owned());
    let marked = html.find(OBJECT_MARK).ok_or_else(unreadable)?;
    let after = &html[marked..];
    let value = after.find(VALUE_MARK).ok_or_else(unreadable)?;
    let start = after[value..].find('{').ok_or_else(unreadable)? + value;
    let object = balanced(&after[start..]).ok_or_else(unreadable)?;
    serde_json::from_str(&without_trailing_commas(object)).map_err(Error::unreadable)
}

fn balanced(text: &str) -> Option<&str> {
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (at, character) in text.char_indices() {
        if let Some(open) = quote {
            match (escaped, character) {
                (true, _) => escaped = false,
                (false, '\\') => escaped = true,
                (false, _) if character == open => quote = None,
                _ => {}
            }
            continue;
        }
        match character {
            '"' | '\'' => quote = Some(character),
            '{' | '[' => depth += 1,
            '}' | ']' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(&text[..=at]);
                }
            }
            _ => {}
        }
    }
    None
}

fn without_trailing_commas(object: &str) -> String {
    let mut out = String::with_capacity(object.len());
    let mut quoted = false;
    let mut escaped = false;
    let characters: Vec<char> = object.chars().collect();
    for (index, character) in characters.iter().copied().enumerate() {
        if quoted {
            out.push(character);
            match (escaped, character) {
                (true, _) => escaped = false,
                (false, '\\') => escaped = true,
                (false, '"') => quoted = false,
                _ => {}
            }
            continue;
        }
        if character == '"' {
            quoted = true;
        }
        if character == ',' {
            let closes = characters[index + 1..]
                .iter()
                .find(|next| !next.is_whitespace())
                .is_some_and(|next| matches!(next, '}' | ']'));
            if closes {
                continue;
            }
        }
        out.push(character);
    }
    out
}
