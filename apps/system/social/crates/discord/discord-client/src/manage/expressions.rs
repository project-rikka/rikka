use discord_core::{
    Emoji, EmojiDraft, EmojiId, RoleId, SoundDraft, SoundId, SpaceEmoji, SpaceId, SpaceSound,
    SpaceSticker, StickerDraft, StickerId,
};
use discord_translate as translate;
use discord_wire as wire;
use rikka_net::Method;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{data_uri, snowflakes};
use crate::client::Client;
use crate::error::Error;
use crate::rest::FormField;

#[derive(Deserialize)]
struct Sounds {
    items: Vec<wire::Sound>,
}

fn sound_emoji(emoji: Option<&Emoji>) -> (Value, Value) {
    match emoji {
        Some(Emoji { id: Some(id), .. }) => (json!(id.to_string()), Value::Null),
        Some(emoji) => (Value::Null, json!(emoji.name)),
        None => (Value::Null, Value::Null),
    }
}

impl Client {
    pub async fn space_emojis(&self, space: &SpaceId) -> discord_core::Result<Vec<SpaceEmoji>> {
        self.fetch(
            format!("/guilds/{space}/emojis"),
            |emojis: Vec<wire::Emoji>| emojis.iter().filter_map(translate::space_emoji).collect(),
        )
        .await
    }

    pub async fn create_emoji(
        &self,
        space: &SpaceId,
        draft: EmojiDraft,
    ) -> discord_core::Result<SpaceEmoji> {
        let body = json!({
            "name": draft.name,
            "image": data_uri(&draft.image.mime, &draft.image.bytes),
            "roles": [],
        });
        self.exchange(
            Method::POST,
            format!("/guilds/{space}/emojis"),
            move |request| request.json(body),
            |emoji: wire::Emoji| {
                translate::space_emoji(&emoji).ok_or_else(|| {
                    Error::Unreadable("Discord answered with an unnamed emoji".into())
                })
            },
        )
        .await
    }

    pub async fn edit_emoji(
        &self,
        space: &SpaceId,
        emoji: &EmojiId,
        name: &str,
        roles: Vec<RoleId>,
    ) -> discord_core::Result<()> {
        self.command(
            Method::PATCH,
            format!("/guilds/{space}/emojis/{emoji}"),
            json!({ "name": name, "roles": snowflakes(&roles) }),
        )
        .await
    }

    pub async fn delete_emoji(&self, space: &SpaceId, emoji: &EmojiId) -> discord_core::Result<()> {
        self.remove(format!("/guilds/{space}/emojis/{emoji}")).await
    }

    pub async fn space_stickers(&self, space: &SpaceId) -> discord_core::Result<Vec<SpaceSticker>> {
        self.fetch(
            format!("/guilds/{space}/stickers"),
            |stickers: Vec<wire::Sticker>| stickers.iter().map(translate::space_sticker).collect(),
        )
        .await
    }

    pub async fn create_sticker(
        &self,
        space: &SpaceId,
        draft: StickerDraft,
    ) -> discord_core::Result<SpaceSticker> {
        let fields = vec![
            ("name".to_owned(), FormField::Text(draft.name)),
            ("description".to_owned(), FormField::Text(draft.description)),
            ("tags".to_owned(), FormField::Text(draft.tags)),
            (
                "file".to_owned(),
                FormField::File {
                    name: draft.file_name,
                    mime: draft.mime,
                    bytes: rikka_net::Bytes::copy_from_slice(&draft.bytes),
                },
            ),
        ];
        self.exchange(
            Method::POST,
            format!("/guilds/{space}/stickers"),
            move |request| request.form(fields),
            |sticker: wire::Sticker| Ok(translate::space_sticker(&sticker)),
        )
        .await
    }

    pub async fn edit_sticker(
        &self,
        space: &SpaceId,
        sticker: &StickerId,
        name: &str,
        description: &str,
        tags: &str,
    ) -> discord_core::Result<()> {
        self.command(
            Method::PATCH,
            format!("/guilds/{space}/stickers/{sticker}"),
            json!({ "name": name, "description": description, "tags": tags }),
        )
        .await
    }

    pub async fn delete_sticker(
        &self,
        space: &SpaceId,
        sticker: &StickerId,
    ) -> discord_core::Result<()> {
        self.remove(format!("/guilds/{space}/stickers/{sticker}"))
            .await
    }

    pub async fn space_sounds(&self, space: &SpaceId) -> discord_core::Result<Vec<SpaceSound>> {
        self.fetch(
            format!("/guilds/{space}/soundboard-sounds"),
            |sounds: Sounds| sounds.items.iter().map(translate::space_sound).collect(),
        )
        .await
    }

    pub async fn create_sound(
        &self,
        space: &SpaceId,
        draft: SoundDraft,
    ) -> discord_core::Result<SpaceSound> {
        let (emoji_id, emoji_name) = sound_emoji(draft.emoji.as_ref());
        self.submit(
            Method::POST,
            format!("/guilds/{space}/soundboard-sounds"),
            json!({
                "name": draft.name,
                "sound": data_uri(&draft.mime, &draft.bytes),
                "volume": draft.volume,
                "emoji_id": emoji_id,
                "emoji_name": emoji_name,
            }),
            |sound: wire::Sound| translate::space_sound(&sound),
        )
        .await
    }

    pub async fn edit_sound(
        &self,
        space: &SpaceId,
        sound: &SoundId,
        name: &str,
        volume: f32,
        emoji: Option<Emoji>,
    ) -> discord_core::Result<()> {
        let (emoji_id, emoji_name) = sound_emoji(emoji.as_ref());
        let body = json!({
            "name": name,
            "volume": volume,
            "emoji_id": emoji_id,
            "emoji_name": emoji_name,
        });
        self.command(
            Method::PATCH,
            format!("/guilds/{space}/soundboard-sounds/{sound}"),
            body,
        )
        .await
    }

    pub async fn delete_sound(&self, space: &SpaceId, sound: &SoundId) -> discord_core::Result<()> {
        self.remove(format!("/guilds/{space}/soundboard-sounds/{sound}"))
            .await
    }
}
