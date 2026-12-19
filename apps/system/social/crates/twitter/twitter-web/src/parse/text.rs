use std::ops::Range;

use serde_json::Value;
use twitter_core::{Mark, Rich, Span, UserId};

use crate::json::{array, at, id, number, owned, text};

#[derive(Clone, Debug)]
pub(crate) struct Entity {
    pub(crate) indices: Range<usize>,
    pub(crate) mark: Option<Mark>,
}

pub(crate) fn indices(value: &Value) -> Option<Range<usize>> {
    let pair = at(value, &["indices"])
        .or_else(|| at(value, &["display_text_range"]))
        .and_then(Value::as_array)?;
    let start = pair.first()?.as_u64()? as usize;
    let end = pair.get(1)?.as_u64()? as usize;
    (start <= end).then_some(start..end)
}

pub(crate) fn mentions(items: &[Value]) -> Vec<Entity> {
    items
        .iter()
        .filter_map(|item| {
            Some(Entity {
                indices: indices(item)?,
                mark: Some(Mark::Mention {
                    handle: owned(item, &["screen_name"])?,
                    user: id::<UserId>(item, &["id_str"]),
                }),
            })
        })
        .collect()
}

pub(crate) fn hashtags(items: &[Value], cashtag: bool) -> Vec<Entity> {
    items
        .iter()
        .filter_map(|item| {
            let tag = owned(item, &["text"]).or_else(|| owned(item, &["tag"]))?;
            Some(Entity {
                indices: indices(item)?,
                mark: Some(if cashtag {
                    Mark::Cashtag(tag)
                } else {
                    Mark::Hashtag(tag)
                }),
            })
        })
        .collect()
}

pub(crate) fn links<'a>(items: impl IntoIterator<Item = &'a Value>) -> Vec<Entity> {
    items
        .into_iter()
        .filter_map(|item| {
            let url = owned(item, &["expanded_url"]).or_else(|| owned(item, &["url"]))?;
            let display = owned(item, &["display_url"]).unwrap_or_else(|| url.clone());
            Some(Entity {
                indices: indices(item)?,
                mark: Some(Mark::Link { url, display }),
            })
        })
        .collect()
}

pub(crate) fn hidden<'a>(items: impl IntoIterator<Item = &'a Value>) -> Vec<Entity> {
    items
        .into_iter()
        .filter_map(|item| {
            Some(Entity {
                indices: indices(item)?,
                mark: None,
            })
        })
        .collect()
}

pub(crate) fn entity_set(set: &Value) -> Vec<Entity> {
    let mut entities = mentions(array(set, &["user_mentions"]));
    entities.extend(hashtags(array(set, &["hashtags"]), false));
    entities.extend(hashtags(array(set, &["symbols"]), true));
    entities.extend(links(array(set, &["urls"])));
    entities
}

pub(crate) fn richtext_styles(tags: &[Value]) -> Vec<(Range<usize>, Mark)> {
    tags.iter()
        .filter_map(|tag| {
            let start = number(tag, &["from_index"])? as usize;
            let end = number(tag, &["to_index"])? as usize;
            let types = at(tag, &["richtext_types"])?.as_array()?;
            Some(types.iter().filter_map(move |kind| match kind.as_str()? {
                "Bold" => Some((start..end, Mark::Bold)),
                "Italic" => Some((start..end, Mark::Italic)),
                _ => None,
            }))
        })
        .flatten()
        .collect()
}

pub(crate) fn build(
    source: &str,
    visible: Option<Range<usize>>,
    mut entities: Vec<Entity>,
    styles: Vec<(Range<usize>, Mark)>,
) -> Rich {
    let offsets: Vec<usize> = source
        .char_indices()
        .map(|(offset, _)| offset)
        .chain(std::iter::once(source.len()))
        .collect();
    let points = offsets.len() - 1;
    let byte = |point: usize| offsets[point.min(points)];
    let visible = visible
        .filter(|range| range.end <= points && range.start <= range.end)
        .unwrap_or(0..points);
    entities.retain(|entity| {
        entity.indices.start >= visible.start
            && entity.indices.end <= visible.end
            && entity.indices.start < entity.indices.end
    });
    entities.sort_by_key(|entity| entity.indices.start);
    let mut out = String::new();
    let mut spans = Vec::new();
    let mut map: Vec<(usize, usize)> = Vec::new();
    let mut at_point = visible.start;
    let push_plain = |out: &mut String, map: &mut Vec<(usize, usize)>, from: usize, to: usize| {
        if from < to {
            map.push((from, out.len()));
            out.push_str(&unescape(&source[byte(from)..byte(to)]));
        }
    };
    for entity in entities {
        if entity.indices.start < at_point {
            continue;
        }
        push_plain(&mut out, &mut map, at_point, entity.indices.start);
        let piece = &source[byte(entity.indices.start)..byte(entity.indices.end)];
        match entity.mark {
            Some(mark) => {
                let start = out.len();
                map.push((entity.indices.start, start));
                match &mark {
                    Mark::Link { display, .. } => out.push_str(display),
                    _ => out.push_str(&unescape(piece)),
                }
                spans.push(Span {
                    range: start..out.len(),
                    mark,
                });
            }
            None => {
                map.push((entity.indices.start, out.len()));
            }
        }
        at_point = entity.indices.end;
    }
    push_plain(&mut out, &mut map, at_point, visible.end);
    map.push((visible.end, out.len()));
    for (range, mark) in styles {
        let start = mapped(&map, range.start, &out);
        let end = mapped(&map, range.end, &out);
        if start < end {
            spans.push(Span {
                range: start..end,
                mark,
            });
        }
    }
    let trimmed_end = out.trim_end().len();
    out.truncate(trimmed_end);
    for span in &mut spans {
        span.range.end = span.range.end.min(trimmed_end);
    }
    Rich::new(out, spans)
}

fn mapped(map: &[(usize, usize)], point: usize, out: &str) -> usize {
    let Some(&(from, base)) = map.iter().rev().find(|(from, _)| *from <= point) else {
        return 0;
    };
    let mut offset = base;
    for _ in from..point {
        match out[offset.min(out.len())..].chars().next() {
            Some(character) => offset += character.len_utf8(),
            None => break,
        }
    }
    offset.min(out.len())
}

#[must_use]
pub fn unescape(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

pub(crate) fn rich_text(value: &Value) -> Rich {
    let source = text(value, &["text"]).unwrap_or_default();
    let entities = array(value, &["entities"])
        .iter()
        .filter_map(|entity| {
            let start = number(entity, &["from_index"])? as usize;
            let end = number(entity, &["to_index"])? as usize;
            let reference = at(entity, &["ref"])?;
            let mark = match crate::json::typename(reference) {
                "TimelineUrl" => {
                    let url = owned(reference, &["url"])?;
                    Mark::Link {
                        display: url.clone(),
                        url,
                    }
                }
                "TimelineRichTextUser" | "TimelineRichTextMention" => Mark::Mention {
                    handle: owned(reference, &["screen_name"]).unwrap_or_default(),
                    user: id::<UserId>(reference, &["user_results", "rest_id"]),
                },
                "TimelineRichTextHashtag" => Mark::Hashtag(owned(reference, &["text"])?),
                "TimelineRichTextCashtag" => Mark::Cashtag(owned(reference, &["text"])?),
                _ => return None,
            };
            Some(Entity {
                indices: start..end,
                mark: Some(mark),
            })
        })
        .collect();
    build_keeping_text(source, entities)
}

fn build_keeping_text(source: &str, entities: Vec<Entity>) -> Rich {
    let offsets: Vec<usize> = source
        .char_indices()
        .map(|(offset, _)| offset)
        .chain(std::iter::once(source.len()))
        .collect();
    let points = offsets.len() - 1;
    let spans = entities
        .into_iter()
        .filter(|entity| entity.indices.end <= points)
        .filter_map(|entity| {
            Some(Span {
                range: offsets[entity.indices.start]..offsets[entity.indices.end],
                mark: entity.mark?,
            })
        })
        .collect();
    Rich::new(source.to_owned(), spans)
}
