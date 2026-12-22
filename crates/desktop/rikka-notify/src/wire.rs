use std::borrow::Cow;
use std::collections::HashMap;

use zbus::message::Message;
use zbus::{Structure, Variant};

use crate::event::{CloseReason, Event, Id};
use crate::notification::Notification;
use crate::picture::{Icon, Picture};

pub(crate) const NAME: &str = "org.freedesktop.Notifications";
pub(crate) const PATH: &str = "/org/freedesktop/Notifications";

const BITS_PER_SAMPLE: i32 = 8;

const CHANNELS: i32 = 4;

const BODY_MARKUP: &str = "body-markup";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BodyFormat {
    Plain,
    Markup,
}

impl BodyFormat {
    pub(crate) fn from_capabilities(capabilities: &[String]) -> BodyFormat {
        match capabilities.iter().any(|known| known == BODY_MARKUP) {
            true => BodyFormat::Markup,
            false => BodyFormat::Plain,
        }
    }

    fn encode(self, text: &str) -> Cow<'_, str> {
        if self == BodyFormat::Plain || !text.contains(['&', '<', '>']) {
            return Cow::Borrowed(text);
        }
        let mut encoded = String::with_capacity(text.len() + 16);
        for character in text.chars() {
            match character {
                '&' => encoded.push_str("&amp;"),
                '<' => encoded.push_str("&lt;"),
                '>' => encoded.push_str("&gt;"),
                other => encoded.push(other),
            }
        }
        Cow::Owned(encoded)
    }
}

pub(crate) type Notify<'a> = (
    &'a str,
    u32,
    &'a str,
    &'a str,
    Cow<'a, str>,
    Vec<&'a str>,
    HashMap<&'static str, Variant<'a>>,
    i32,
);

pub(crate) fn notify(notification: &Notification, body: BodyFormat) -> Notify<'_> {
    let app_icon = match &notification.icon {
        Some(Icon::Named(name)) => name.as_str(),
        Some(Icon::Picture(_)) | None => "",
    };
    let actions = notification
        .actions
        .iter()
        .flat_map(|action| [action.key.as_str(), action.label.as_str()])
        .collect();
    (
        &notification.app_name,
        notification.replaces.map_or(0, Id::get),
        app_icon,
        &notification.summary,
        body.encode(&notification.body),
        actions,
        hints(notification),
        notification.timeout.milliseconds(),
    )
}

fn hints(notification: &Notification) -> HashMap<&'static str, Variant<'_>> {
    let mut hints = HashMap::new();
    hints.insert("urgency", Variant::U8(notification.urgency.level()));
    if let Some(entry) = &notification.desktop_entry {
        hints.insert("desktop-entry", Variant::from(entry.as_str()));
    }
    if let Some(category) = &notification.category {
        hints.insert("category", Variant::from(category.as_str()));
    }
    if notification.transient {
        hints.insert("transient", Variant::Bool(true));
    }
    if notification.resident {
        hints.insert("resident", Variant::Bool(true));
    }
    if let Some(Icon::Picture(picture)) = &notification.icon {
        hints.insert("image-data", Variant::Structure(image_data(picture)));
    }
    hints
}

fn image_data(picture: &Picture) -> Structure<'_> {
    let side = |length: u32| i32::try_from(length).unwrap_or(i32::MAX);
    Structure::builder()
        .add_field(side(picture.width()))
        .add_field(side(picture.height()))
        .add_field(side(picture.stride()))
        .add_field(true)
        .add_field(BITS_PER_SAMPLE)
        .add_field(CHANNELS)
        .add_field(picture.pixels())
        .build()
        .expect("seven fields always make a structure")
}

pub(crate) fn event_of(message: &Message) -> Option<Event> {
    let header = message.header();
    let member = header.member()?;
    let body = message.body();
    match member.as_str() {
        "ActionInvoked" => {
            let (id, key): (u32, String) = body.deserialize().ok()?;
            Some(Event::ActionInvoked {
                id: Id::new(id)?,
                key,
            })
        }
        "ActivationToken" => {
            let (id, token): (u32, String) = body.deserialize().ok()?;
            Some(Event::ActivationToken {
                id: Id::new(id)?,
                token,
            })
        }
        "NotificationClosed" => {
            let (id, reason): (u32, u32) = body.deserialize().ok()?;
            Some(Event::Closed {
                id: Id::new(id)?,
                reason: CloseReason::from_code(reason),
            })
        }
        _ => None,
    }
}
