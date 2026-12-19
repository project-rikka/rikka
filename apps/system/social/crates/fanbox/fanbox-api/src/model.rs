use std::collections::HashMap;

use jiff::Timestamp;
use serde::{Deserialize, Deserializer};
use serde_json::Value;
use social_kit::{Mark, Rich};

use crate::address::Address;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PostId(pub String);

impl std::fmt::Display for PostId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(formatter)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Person {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Neighbour {
    pub id: PostId,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Post {
    pub id: PostId,
    pub title: String,
    pub creator: String,
    pub author: Person,
    pub fee: u32,
    pub published: Timestamp,
    pub tags: Vec<String>,
    pub likes: u64,
    pub comments: u64,
    pub liked: bool,
    pub restricted: bool,
    pub adult: bool,
    pub cover: Option<String>,
    pub excerpt: String,
}

impl Post {
    #[must_use]
    pub fn with_like(&self) -> Post {
        let mut liked = self.clone();
        if !liked.liked {
            liked.liked = true;
            liked.likes += 1;
        }
        liked
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Article {
    pub post: Post,
    pub pieces: Vec<Piece>,
    pub previous: Option<Neighbour>,
    pub next: Option<Neighbour>,
    pub commenting: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Image {
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub original: String,
    pub thumbnail: String,
    pub extension: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct File {
    pub id: String,
    pub name: String,
    pub extension: String,
    pub size: u64,
    pub url: String,
}

impl File {
    #[must_use]
    pub fn file_name(&self) -> String {
        match self.extension.is_empty() {
            true => self.name.clone(),
            false => format!("{}.{}", self.name, self.extension),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Piece {
    Paragraph(Rich),
    Heading(String),
    Image(Image),
    File(File),
    Link { url: String, title: Option<String> },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Creator {
    pub id: String,
    pub user: Person,
    pub description: Rich,
    pub cover: Option<String>,
    pub links: Vec<String>,
    pub followed: bool,
    pub supported: bool,
    pub adult: bool,
    pub showcase: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Plan {
    pub id: String,
    pub title: String,
    pub fee: u32,
    pub description: String,
    pub cover: Option<String>,
    pub creator: String,
    pub user: Option<Person>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Comment {
    pub id: String,
    pub body: String,
    pub at: Timestamp,
    pub likes: u64,
    pub liked: bool,
    pub own: bool,
    pub user: Person,
    pub replies: Vec<Comment>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Notice {
    pub id: String,
    pub kind: String,
    pub at: Timestamp,
    pub title: String,
    pub detail: String,
    pub picture: Option<String>,
    pub target: Option<Address>,
}

pub(crate) fn nullable<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

fn number_or_text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    Ok(match Option::<Value>::deserialize(deserializer)? {
        Some(Value::String(text)) => text,
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    })
}

pub(crate) fn timestamp(text: &str) -> Timestamp {
    text.parse().unwrap_or(Timestamp::UNIX_EPOCH)
}

fn present(text: Option<String>) -> Option<String> {
    text.filter(|text| !text.trim().is_empty())
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WirePerson {
    #[serde(default, deserialize_with = "number_or_text")]
    user_id: String,
    #[serde(default, deserialize_with = "nullable")]
    name: String,
    #[serde(default, deserialize_with = "nullable")]
    icon_url: Option<String>,
}

impl From<WirePerson> for Person {
    fn from(wire: WirePerson) -> Person {
        Person {
            id: wire.user_id,
            name: wire.name,
            icon: present(wire.icon_url),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct WireCover {
    #[serde(default, deserialize_with = "nullable")]
    url: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireNeighbour {
    #[serde(default, deserialize_with = "number_or_text")]
    id: String,
    #[serde(default, deserialize_with = "nullable")]
    title: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WirePost {
    #[serde(deserialize_with = "number_or_text")]
    id: String,
    #[serde(default, deserialize_with = "nullable")]
    title: String,
    #[serde(default, deserialize_with = "nullable")]
    fee_required: u32,
    #[serde(default, deserialize_with = "nullable")]
    published_datetime: String,
    #[serde(default, deserialize_with = "nullable")]
    tags: Vec<String>,
    #[serde(default, deserialize_with = "nullable")]
    like_count: u64,
    #[serde(default, deserialize_with = "nullable")]
    comment_count: u64,
    #[serde(default, deserialize_with = "nullable")]
    is_liked: bool,
    #[serde(default, deserialize_with = "nullable")]
    is_restricted: bool,
    #[serde(default, deserialize_with = "nullable")]
    user: WirePerson,
    #[serde(default, deserialize_with = "nullable")]
    creator_id: String,
    #[serde(default, deserialize_with = "nullable")]
    has_adult_content: bool,
    #[serde(default, deserialize_with = "nullable")]
    cover: WireCover,
    #[serde(default, deserialize_with = "nullable")]
    cover_image_url: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    image_for_share: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    excerpt: String,
    #[serde(default, rename = "type", deserialize_with = "nullable")]
    kind: String,
    #[serde(default)]
    body: Option<Value>,
    #[serde(default, deserialize_with = "nullable")]
    prev_post: Option<WireNeighbour>,
    #[serde(default, deserialize_with = "nullable")]
    next_post: Option<WireNeighbour>,
    #[serde(default, deserialize_with = "nullable")]
    is_commenting_restricted: bool,
}

impl WirePost {
    fn summary(&mut self) -> Post {
        let cover = present(self.cover.url.take())
            .or_else(|| present(self.cover_image_url.take()))
            .or_else(|| present(self.image_for_share.take()));
        Post {
            id: PostId(std::mem::take(&mut self.id)),
            title: std::mem::take(&mut self.title),
            creator: std::mem::take(&mut self.creator_id),
            author: Person::from(std::mem::take(&mut self.user)),
            fee: self.fee_required,
            published: timestamp(&self.published_datetime),
            tags: std::mem::take(&mut self.tags),
            likes: self.like_count,
            comments: self.comment_count,
            liked: self.is_liked,
            restricted: self.is_restricted,
            adult: self.has_adult_content,
            cover,
            excerpt: std::mem::take(&mut self.excerpt),
        }
    }
}

impl From<WirePost> for Post {
    fn from(mut wire: WirePost) -> Post {
        wire.summary()
    }
}

impl From<WirePost> for Article {
    fn from(mut wire: WirePost) -> Article {
        let post = wire.summary();
        let pieces = wire
            .body
            .as_ref()
            .filter(|body| body.is_object())
            .map(|body| pieces(&wire.kind, body))
            .unwrap_or_default();
        let neighbour = |wire: Option<WireNeighbour>| {
            wire.filter(|neighbour| !neighbour.id.is_empty())
                .map(|neighbour| Neighbour {
                    id: PostId(neighbour.id),
                    title: neighbour.title,
                })
        };
        Article {
            post,
            pieces,
            previous: neighbour(wire.prev_post),
            next: neighbour(wire.next_post),
            commenting: !wire.is_commenting_restricted,
        }
    }
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireImage {
    #[serde(default, deserialize_with = "number_or_text")]
    id: String,
    #[serde(default, deserialize_with = "nullable")]
    extension: String,
    #[serde(default, deserialize_with = "nullable")]
    width: u32,
    #[serde(default, deserialize_with = "nullable")]
    height: u32,
    #[serde(default, deserialize_with = "nullable")]
    original_url: String,
    #[serde(default, deserialize_with = "nullable")]
    thumbnail_url: String,
}

impl From<WireImage> for Image {
    fn from(wire: WireImage) -> Image {
        let thumbnail = match wire.thumbnail_url.is_empty() {
            true => wire.original_url.clone(),
            false => wire.thumbnail_url,
        };
        Image {
            id: wire.id,
            width: wire.width,
            height: wire.height,
            original: wire.original_url,
            thumbnail,
            extension: wire.extension,
        }
    }
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireFile {
    #[serde(default, deserialize_with = "number_or_text")]
    id: String,
    #[serde(default, deserialize_with = "nullable")]
    name: String,
    #[serde(default, deserialize_with = "nullable")]
    extension: String,
    #[serde(default, deserialize_with = "nullable")]
    size: u64,
    #[serde(default, deserialize_with = "nullable")]
    url: String,
}

impl From<WireFile> for File {
    fn from(wire: WireFile) -> File {
        File {
            id: wire.id,
            name: wire.name,
            extension: wire.extension,
            size: wire.size,
            url: wire.url,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct WireSpan {
    #[serde(default, rename = "type", deserialize_with = "nullable")]
    kind: String,
    #[serde(default, deserialize_with = "nullable")]
    offset: usize,
    #[serde(default, deserialize_with = "nullable")]
    length: usize,
    #[serde(default, deserialize_with = "nullable")]
    url: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireBlock {
    #[serde(default, rename = "type", deserialize_with = "nullable")]
    kind: String,
    #[serde(default, deserialize_with = "nullable")]
    text: String,
    #[serde(default, deserialize_with = "nullable")]
    image_id: String,
    #[serde(default, deserialize_with = "nullable")]
    file_id: String,
    #[serde(default, deserialize_with = "nullable")]
    embed_id: String,
    #[serde(default, deserialize_with = "nullable")]
    url_embed_id: String,
    #[serde(default, deserialize_with = "nullable")]
    styles: Vec<WireSpan>,
    #[serde(default, deserialize_with = "nullable")]
    links: Vec<WireSpan>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireEmbed {
    #[serde(default, deserialize_with = "nullable")]
    service_provider: String,
    #[serde(default, deserialize_with = "number_or_text")]
    content_id: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireBody {
    #[serde(default, deserialize_with = "nullable")]
    text: String,
    #[serde(default, deserialize_with = "nullable")]
    html: String,
    #[serde(default, deserialize_with = "nullable")]
    images: Vec<WireImage>,
    #[serde(default, deserialize_with = "nullable")]
    files: Vec<WireFile>,
    #[serde(default, deserialize_with = "nullable")]
    video: Option<WireEmbed>,
    #[serde(default, deserialize_with = "nullable")]
    blocks: Vec<WireBlock>,
    #[serde(default, deserialize_with = "nullable")]
    image_map: HashMap<String, WireImage>,
    #[serde(default, deserialize_with = "nullable")]
    file_map: HashMap<String, WireFile>,
    #[serde(default, deserialize_with = "nullable")]
    embed_map: HashMap<String, WireEmbed>,
    #[serde(default, deserialize_with = "nullable")]
    url_embed_map: HashMap<String, Value>,
}

fn pieces(kind: &str, body: &Value) -> Vec<Piece> {
    let body = match WireBody::deserialize(body) {
        Ok(body) => body,
        Err(error) => {
            tracing::debug!("unreadable FANBOX post body: {error}");
            return Vec::new();
        }
    };
    let mut pieces = Vec::new();
    match kind {
        "article" => {
            for block in &body.blocks {
                if let Some(piece) = block_piece(block, &body) {
                    pieces.push(piece);
                }
            }
        }
        "entry" => {
            let rich = Rich::from_html(&body.html);
            if !rich.is_empty() {
                pieces.push(Piece::Paragraph(rich));
            }
        }
        _ => {
            if let Some(video) = &body.video
                && let Some(url) = embed_url(video)
            {
                pieces.push(Piece::Link { url, title: None });
            }
            pieces.extend(
                body.images
                    .iter()
                    .cloned()
                    .map(|image| Piece::Image(image.into())),
            );
            pieces.extend(
                body.files
                    .iter()
                    .cloned()
                    .map(|file| Piece::File(file.into())),
            );
            if !body.text.trim().is_empty() {
                pieces.push(Piece::Paragraph(Rich::linked(body.text.trim())));
            }
        }
    }
    pieces
}

fn block_piece(block: &WireBlock, body: &WireBody) -> Option<Piece> {
    Some(match block.kind.as_str() {
        "p" => {
            let mut rich = Rich::plain(block.text.clone());
            for style in &block.styles {
                if style.kind == "bold" {
                    rich.mark_utf16(style.offset, style.length, Mark::Bold);
                }
            }
            for link in &block.links {
                if !link.url.is_empty() {
                    rich.mark_utf16(link.offset, link.length, Mark::Link(link.url.clone()));
                }
            }
            Piece::Paragraph(rich)
        }
        "header" => Piece::Heading(block.text.clone()),
        "image" => Piece::Image(body.image_map.get(&block.image_id)?.clone().into()),
        "file" => Piece::File(body.file_map.get(&block.file_id)?.clone().into()),
        "embed" => Piece::Link {
            url: embed_url(body.embed_map.get(&block.embed_id)?)?,
            title: None,
        },
        "url_embed" => url_embed(body.url_embed_map.get(&block.url_embed_id)?)?,
        _ => return None,
    })
}

fn embed_url(embed: &WireEmbed) -> Option<String> {
    let id = embed.content_id.as_str();
    if id.is_empty() {
        return None;
    }
    Some(match embed.service_provider.as_str() {
        "youtube" => format!("https://www.youtube.com/watch?v={id}"),
        "vimeo" => format!("https://vimeo.com/{id}"),
        "soundcloud" => format!("https://soundcloud.com/{id}"),
        "twitter" => format!("https://x.com/i/web/status/{id}"),
        "google_forms" => format!("https://docs.google.com/forms/d/e/{id}/viewform"),
        "gist" => format!("https://gist.github.com/{id}"),
        "fanbox" => format!("https://www.fanbox.cc/{id}"),
        _ => return None,
    })
}

fn url_embed(value: &Value) -> Option<Piece> {
    let text = |value: &Value, key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    match value
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or_default()
    {
        "fanbox.post" => {
            let post = value.get("postInfo")?;
            let id = text(post, "id")?;
            let creator = text(post, "creatorId")?;
            Some(Piece::Link {
                url: Address::Post {
                    creator: Some(creator),
                    id: PostId(id),
                }
                .url(),
                title: text(post, "title"),
            })
        }
        "fanbox.creator" => {
            let profile = value.get("profile")?;
            let creator = text(profile, "creatorId")?;
            Some(Piece::Link {
                url: Address::Creator(creator).url(),
                title: profile.get("user").and_then(|user| text(user, "name")),
            })
        }
        _ => {
            let url = text(value, "url").or_else(|| {
                let html = text(value, "html")?;
                let rich = Rich::from_html(&html);
                rich.links().next().map(|(_, url)| url.to_owned())
            })?;
            Some(Piece::Link {
                title: text(value, "host"),
                url,
            })
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireShowcase {
    #[serde(default, deserialize_with = "nullable")]
    image_url: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    thumbnail_url: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireCreator {
    #[serde(default, deserialize_with = "nullable")]
    creator_id: String,
    #[serde(default, deserialize_with = "nullable")]
    user: WirePerson,
    #[serde(default, deserialize_with = "nullable")]
    description: String,
    #[serde(default, deserialize_with = "nullable")]
    cover_image_url: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    profile_links: Vec<String>,
    #[serde(default, deserialize_with = "nullable")]
    profile_items: Vec<WireShowcase>,
    #[serde(default, deserialize_with = "nullable")]
    is_followed: bool,
    #[serde(default, deserialize_with = "nullable")]
    is_supported: bool,
    #[serde(default, deserialize_with = "nullable")]
    has_adult_content: bool,
}

impl From<WireCreator> for Creator {
    fn from(wire: WireCreator) -> Creator {
        Creator {
            id: wire.creator_id,
            user: Person::from(wire.user),
            description: Rich::linked(wire.description.trim()),
            cover: present(wire.cover_image_url),
            links: wire.profile_links,
            followed: wire.is_followed,
            supported: wire.is_supported,
            adult: wire.has_adult_content,
            showcase: wire
                .profile_items
                .into_iter()
                .filter_map(|item| present(item.thumbnail_url).or(present(item.image_url)))
                .collect(),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WirePlan {
    #[serde(default, deserialize_with = "number_or_text")]
    id: String,
    #[serde(default, deserialize_with = "nullable")]
    title: String,
    #[serde(default, deserialize_with = "nullable")]
    fee: u32,
    #[serde(default, deserialize_with = "nullable")]
    description: String,
    #[serde(default, deserialize_with = "nullable")]
    cover_image_url: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    creator_id: String,
    #[serde(default)]
    user: Option<WirePerson>,
}

impl From<WirePlan> for Plan {
    fn from(wire: WirePlan) -> Plan {
        Plan {
            id: wire.id,
            title: wire.title,
            fee: wire.fee,
            description: wire.description,
            cover: present(wire.cover_image_url),
            creator: wire.creator_id,
            user: wire.user.map(Person::from),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireComment {
    #[serde(default, deserialize_with = "number_or_text")]
    id: String,
    #[serde(default, deserialize_with = "nullable")]
    body: String,
    #[serde(default, deserialize_with = "nullable")]
    created_datetime: String,
    #[serde(default, deserialize_with = "nullable")]
    like_count: u64,
    #[serde(default, deserialize_with = "nullable")]
    is_liked: bool,
    #[serde(default, deserialize_with = "nullable")]
    is_own: bool,
    #[serde(default, deserialize_with = "nullable")]
    user: WirePerson,
    #[serde(default, deserialize_with = "nullable")]
    replies: Vec<WireComment>,
}

impl From<WireComment> for Comment {
    fn from(wire: WireComment) -> Comment {
        Comment {
            id: wire.id,
            body: wire.body,
            at: timestamp(&wire.created_datetime),
            likes: wire.like_count,
            liked: wire.is_liked,
            own: wire.is_own,
            user: Person::from(wire.user),
            replies: wire.replies.into_iter().map(Comment::from).collect(),
        }
    }
}

pub(crate) fn notice(value: &Value) -> Option<Notice> {
    let text = |value: &Value, key: &str| {
        value
            .get(key)
            .and_then(|found| match found {
                Value::String(text) => Some(text.clone()),
                Value::Number(number) => Some(number.to_string()),
                _ => None,
            })
            .filter(|text| !text.is_empty())
    };
    let id = text(value, "id")?;
    let post = value.get("post").filter(|post| post.is_object());
    let creator = value.get("creator").filter(|creator| creator.is_object());
    let person = post
        .and_then(|post| post.get("user"))
        .or_else(|| creator.and_then(|creator| creator.get("user")))
        .or_else(|| value.get("user"))
        .and_then(|user| WirePerson::deserialize(user).ok())
        .map(Person::from);
    let target = post
        .and_then(|post| {
            Some(Address::Post {
                creator: text(post, "creatorId"),
                id: PostId(text(post, "id")?),
            })
        })
        .or_else(|| {
            creator
                .and_then(|creator| text(creator, "creatorId"))
                .map(Address::Creator)
        });
    let at = ["notifiedDatetime", "createdDatetime", "publishedDatetime"]
        .iter()
        .find_map(|key| text(value, key))
        .map_or(Timestamp::UNIX_EPOCH, |at| timestamp(&at));
    Some(Notice {
        id,
        kind: text(value, "type").unwrap_or_default(),
        at,
        title: post
            .and_then(|post| text(post, "title"))
            .or_else(|| text(value, "title"))
            .or_else(|| text(value, "message"))
            .unwrap_or_default(),
        detail: person
            .as_ref()
            .map(|person| person.name.clone())
            .unwrap_or_default(),
        picture: post
            .and_then(|post| {
                text(post, "coverImageUrl")
                    .or_else(|| post.get("cover").and_then(|cover| text(cover, "url")))
            })
            .or_else(|| person.and_then(|person| person.icon)),
        target,
    })
}
