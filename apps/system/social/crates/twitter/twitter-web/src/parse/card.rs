use std::collections::HashMap;

use serde_json::Value;
use twitter_core::{Card, Choice, LinkCard, Poll};

use crate::json::{array, at, owned, text};

const IMAGE_KEYS: [&str; 6] = [
    "summary_photo_image_large",
    "photo_image_full_size_large",
    "thumbnail_image_large",
    "player_image_large",
    "summary_photo_image",
    "thumbnail_image",
];

pub(crate) fn card(value: &Value) -> Option<Card> {
    let legacy = at(value, &["legacy"]).unwrap_or(value);
    let name = text(legacy, &["name"])?;
    let bindings: HashMap<&str, &Value> = array(legacy, &["binding_values"])
        .iter()
        .filter_map(|binding| Some((text(binding, &["key"])?, at(binding, &["value"])?)))
        .collect();
    let string = |key: &str| {
        bindings
            .get(key)
            .and_then(|value| owned(value, &["string_value"]))
    };
    if name.starts_with("poll") {
        let choices = (1..=4)
            .map_while(|index| {
                Some(Choice {
                    label: string(&format!("choice{index}_label"))?,
                    votes: string(&format!("choice{index}_count"))
                        .and_then(|count| count.parse().ok())
                        .unwrap_or(0),
                })
            })
            .collect::<Vec<_>>();
        if choices.is_empty() {
            return None;
        }
        let ends_at = string("end_datetime_utc").and_then(|end| end.parse().ok());
        let closed = bindings
            .get("counts_are_final")
            .and_then(|value| at(value, &["boolean_value"]))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        return Some(Card::Poll(Poll {
            card_uri: owned(legacy, &["url"]).or_else(|| string("api"))?,
            card_name: name.to_owned(),
            choices,
            ends_at,
            closed,
            voted: string("selected_choice")
                .and_then(|choice| choice.parse::<usize>().ok())
                .and_then(|choice| choice.checked_sub(1)),
        }));
    }
    let url = string("card_url").or_else(|| owned(legacy, &["url"]))?;
    let title = string("title")?;
    let image = IMAGE_KEYS.iter().find_map(|key| {
        bindings
            .get(key)
            .and_then(|value| owned(value, &["image_value", "url"]))
    });
    Some(Card::Link(LinkCard {
        url,
        title,
        description: string("description").unwrap_or_default(),
        domain: string("vanity_url")
            .or_else(|| string("domain"))
            .unwrap_or_default(),
        image,
        large: name.contains("large_image") || name == "player",
    }))
}
