use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::error::{Error, Result};
use crate::model::{
    Article, Comment, Creator, Notice, Plan, Post, WireComment, WireCreator, WirePlan, WirePost,
    notice,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Cursor(pub Vec<String>);

impl Cursor {
    #[must_use]
    pub fn split(&self) -> Option<(String, Option<Cursor>)> {
        let (first, rest) = self.0.split_first()?;
        let rest = (!rest.is_empty()).then(|| Cursor(rest.to_vec()));
        Some((first.clone(), rest))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub next: Option<Cursor>,
}

impl<T> Default for Page<T> {
    fn default() -> Page<T> {
        Page {
            items: Vec::new(),
            next: None,
        }
    }
}

impl<T> Page<T> {
    pub fn append(&mut self, more: Page<T>) {
        self.items.extend(more.items);
        self.next = more.next;
    }
}

fn body(value: &Value) -> Result<&Value> {
    value
        .get("body")
        .ok_or_else(|| Error::Unreadable("the answer has no body".to_owned()))
}

fn listed<'a>(body: &'a Value, keys: &[&str]) -> &'a [Value] {
    if let Some(items) = body.as_array() {
        return items;
    }
    keys.iter()
        .find_map(|key| body.get(*key).and_then(Value::as_array))
        .map_or(&[], Vec::as_slice)
}

fn read<W, T>(items: &[Value]) -> Vec<T>
where
    W: DeserializeOwned,
    T: From<W>,
{
    items
        .iter()
        .filter_map(|item| match W::deserialize(item) {
            Ok(wire) => Some(T::from(wire)),
            Err(error) => {
                tracing::debug!("skipped an unreadable FANBOX entry: {error}");
                None
            }
        })
        .collect()
}

fn next_url(body: &Value) -> Option<Cursor> {
    body.get("nextUrl")
        .and_then(Value::as_str)
        .filter(|url| !url.is_empty())
        .map(|url| Cursor(vec![url.to_owned()]))
}

pub fn posts(value: &Value) -> Result<Page<Post>> {
    let body = body(value)?;
    Ok(Page {
        items: read::<WirePost, Post>(listed(body, &["items", "posts"])),
        next: next_url(body),
    })
}

pub fn creator_pages(value: &Value) -> Result<Vec<String>> {
    Ok(listed(body(value)?, &["items"])
        .iter()
        .filter_map(Value::as_str)
        .filter(|url| !url.is_empty())
        .map(str::to_owned)
        .collect())
}

pub fn article(value: &Value) -> Result<Article> {
    let body = body(value)?;
    let post = body
        .get("post")
        .filter(|post| post.is_object())
        .unwrap_or(body);
    WirePost::deserialize(post)
        .map(Article::from)
        .map_err(Error::unreadable)
}

pub fn comments(value: &Value) -> Result<Page<Comment>> {
    let body = body(value)?;
    let list = body.get("commentList").unwrap_or(body);
    Ok(Page {
        items: read::<WireComment, Comment>(listed(list, &["items"])),
        next: next_url(list),
    })
}

pub fn creator(value: &Value) -> Result<Creator> {
    WireCreator::deserialize(body(value)?)
        .map(Creator::from)
        .map_err(Error::unreadable)
        .and_then(|creator| match creator.id.is_empty() {
            true => Err(Error::Missing("the creator".to_owned())),
            false => Ok(creator),
        })
}

pub fn creators(value: &Value) -> Result<Vec<Creator>> {
    Ok(
        read::<WireCreator, Creator>(listed(body(value)?, &["creators", "items"]))
            .into_iter()
            .filter(|creator| !creator.id.is_empty())
            .collect(),
    )
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Found {
    pub creators: Vec<Creator>,
    pub next: Option<u32>,
}

pub fn found_creators(value: &Value) -> Result<Found> {
    let body = body(value)?;
    Ok(Found {
        creators: creators(value)?,
        next: body
            .get("nextPageNumber")
            .and_then(Value::as_u64)
            .and_then(|page| u32::try_from(page).ok()),
    })
}

pub fn plans(value: &Value) -> Result<Vec<Plan>> {
    Ok(read::<WirePlan, Plan>(listed(
        body(value)?,
        &["plans", "items"],
    )))
}

pub fn notices(value: &Value) -> Result<Page<Notice>> {
    let body = body(value)?;
    Ok(Page {
        items: listed(body, &["items"]).iter().filter_map(notice).collect(),
        next: next_url(body),
    })
}

pub fn unread(value: &Value) -> Result<u32> {
    Ok(body(value)?
        .get("count")
        .and_then(Value::as_u64)
        .and_then(|count| u32::try_from(count).ok())
        .unwrap_or_default())
}
