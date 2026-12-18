use std::future::Future;

use discord_client::Client;
use discord_core::{
    Emoji, EmojiDraft, EmojiId, ImageUpload, SoundDraft, SoundId, SpaceEmoji, SpaceId, SpaceSound,
    SpaceSticker, StickerDraft, StickerId,
};
use rikka_app::prelude::*;

use crate::chat::Chat;
use crate::manage::{Picked, Prompt, pick_file, pick_picture};
use crate::space_admin::{SpaceAdmin, Upload};

const EMOJI_SIDE: u32 = 128;
const EMOJI_LIMIT: u64 = 256 * 1024;
const STICKER_LIMIT: u64 = 512 * 1024;
const SOUND_LIMIT: u64 = 512 * 1024;
const STICKER_TYPES: [&str; 3] = ["image/png", "image/gif", "application/json"];
const SOUND_TYPES: [&str; 2] = ["audio/mpeg", "audio/ogg"];
const SHORTEST_NAME: usize = 2;
pub const LONGEST_NAME: usize = 32;
const DEFAULT_VOLUME: f32 = 1.0;

fn emoji_name(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|character| match character.is_ascii_alphanumeric() {
            true => character,
            false => '_',
        })
        .take(LONGEST_NAME)
        .collect();
    match cleaned.len() < SHORTEST_NAME {
        true => format!("emoji_{cleaned}"),
        false => cleaned,
    }
}

impl SpaceAdmin {
    fn begin_upload(&mut self, upload: Upload, name: &str, tags: &str, description: &str) {
        self.docs.upload_name.reset(name);
        self.docs.upload_tags.reset(tags);
        self.docs.upload_description.reset(description);
        self.upload.set(Some(upload));
    }

    pub fn edit_sticker(&mut self, sticker: &SpaceSticker) {
        self.begin_upload(
            Upload::EditSticker(sticker.id),
            &sticker.name,
            &sticker.tags,
            sticker.description.as_deref().unwrap_or_default(),
        );
    }

    pub fn edit_sound(&mut self, sound: &SpaceSound) {
        let emoji = sound
            .emoji
            .as_ref()
            .map(|emoji| match emoji.id {
                Some(id) => id.to_string(),
                None => emoji.name.clone(),
            })
            .unwrap_or_default();
        self.begin_upload(
            Upload::EditSound {
                id: sound.id,
                volume: sound.volume,
            },
            &sound.name,
            &emoji,
            "",
        );
    }

    pub fn set_upload_volume(&mut self, volume: f32) {
        let changed = match (*self.upload).clone() {
            Some(Upload::Sound { picked, .. }) => Some(Upload::Sound { picked, volume }),
            Some(Upload::EditSound { id, .. }) => Some(Upload::EditSound { id, volume }),
            other => other,
        };
        self.upload.set(changed);
    }
}

fn store<T: PartialEq>(slot: &mut Tracked<super::Load<T>>, result: Result<T, String>) {
    slot.set(Some(result));
}

impl Chat {
    pub(super) fn load_emojis(&mut self) {
        self.fetch(
            |client, space| async move { client.space_emojis(&space).await },
            |admin, emojis| store(&mut admin.emojis, emojis),
        );
    }

    pub(super) fn load_stickers(&mut self) {
        self.fetch(
            |client, space| async move { client.space_stickers(&space).await },
            |admin, stickers| store(&mut admin.stickers, stickers),
        );
    }

    pub(super) fn load_sounds(&mut self) {
        self.fetch(
            |client, space| async move { client.space_sounds(&space).await },
            |admin, sounds| store(&mut admin.sounds, sounds),
        );
    }

    pub fn upload_emoji(&mut self) {
        let parent = window_identifier();
        spawn_blocking(
            move || pick_picture(parent, EMOJI_SIDE, EMOJI_LIMIT),
            |chat: &mut Chat, picked: Result<Option<(String, ImageUpload)>, String>| match picked {
                Ok(Some((name, image))) => chat.create_emoji(emoji_name(&name), image),
                Ok(None) => {}
                Err(error_message) => chat.manage_failed(error_message),
            },
        );
    }

    fn create_emoji(&mut self, name: String, image: ImageUpload) {
        let Some((key, space)) = self.admin_target() else {
            return;
        };
        let draft = EmojiDraft { name, image };
        self.act(
            &key,
            move |client| {
                let draft = draft.clone();
                async move { client.create_emoji(&space, draft).await }
            },
            move |chat: &mut Chat, created: SpaceEmoji| {
                if let Some(admin) = chat.admin_for(space)
                    && let Some(Ok(mut emojis)) = (*admin.emojis).clone()
                {
                    emojis.push(created);
                    admin.emojis.set(Some(Ok(emojis)));
                }
            },
        );
    }

    pub fn rename_emoji(&mut self, emoji: &EmojiId) {
        let Some((key, space)) = self.admin_target() else {
            return;
        };
        let name = emoji_name(self.space_admin().docs.rename.text().trim());
        let roles = match self.space_admin().emojis.as_ref() {
            Some(Ok(emojis)) => emojis
                .iter()
                .find(|known| known.id == *emoji)
                .map(|known| known.roles.clone())
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        let emoji = *emoji;
        self.space_admin_mut().renaming.set(None);
        self.act(
            &key,
            move |client| {
                let (name, roles) = (name.clone(), roles.clone());
                async move { client.edit_emoji(&space, &emoji, &name, roles).await }
            },
            |chat: &mut Chat, ()| chat.load_emojis(),
        );
    }

    pub fn ask_delete_emoji(&mut self, emoji: &EmojiId) {
        let emoji = *emoji;
        self.confirm_delete(
            tr!("discord.admin.delete-emoji"),
            move |client, space| async move { client.delete_emoji(&space, &emoji).await },
            Chat::load_emojis,
        );
    }

    pub fn pick_sticker(&mut self) {
        let parent = window_identifier();
        spawn_blocking(
            move || {
                pick_file(
                    parent,
                    tr!("discord.admin.upload-sticker"),
                    &STICKER_TYPES,
                    STICKER_LIMIT,
                )
            },
            |chat: &mut Chat, picked: Result<Option<Picked>, String>| match picked {
                Ok(Some(picked)) => {
                    let name = picked.name.clone();
                    chat.space_admin_mut()
                        .begin_upload(Upload::Sticker(picked), &name, "", "");
                }
                Ok(None) => {}
                Err(error_message) => chat.manage_failed(error_message),
            },
        );
    }

    pub fn pick_sound(&mut self) {
        let parent = window_identifier();
        spawn_blocking(
            move || {
                pick_file(
                    parent,
                    tr!("discord.admin.upload-sound"),
                    &SOUND_TYPES,
                    SOUND_LIMIT,
                )
            },
            |chat: &mut Chat, picked: Result<Option<Picked>, String>| match picked {
                Ok(Some(picked)) => {
                    let name = picked.name.clone();
                    chat.space_admin_mut().begin_upload(
                        Upload::Sound {
                            picked,
                            volume: DEFAULT_VOLUME,
                        },
                        &name,
                        "",
                        "",
                    );
                }
                Ok(None) => {}
                Err(error_message) => chat.manage_failed(error_message),
            },
        );
    }

    pub fn submit_upload(&mut self) {
        let Some((key, space)) = self.admin_target() else {
            return;
        };
        let admin = self.space_admin();
        let Some(upload) = admin.upload.as_ref().cloned() else {
            return;
        };
        let name = admin.docs.upload_name.text().trim().to_owned();
        let tags = admin.docs.upload_tags.text().trim().to_owned();
        let description = admin.docs.upload_description.text().trim().to_owned();
        let emoji = typed_emoji(&tags);
        let reload: fn(&mut Chat) = match upload {
            Upload::Sticker(_) | Upload::EditSticker(_) => Chat::load_stickers,
            Upload::Sound { .. } | Upload::EditSound { .. } => Chat::load_sounds,
        };
        self.space_admin_mut().saving.set(true);
        let settled = move |chat: &mut Chat, saved: Option<()>| {
            chat.admin_saved(space);
            if saved.is_some() {
                chat.space_admin_mut().upload.set(None);
                reload(chat);
            }
        };
        match upload {
            Upload::Sticker(picked) => {
                let draft = StickerDraft {
                    name,
                    description,
                    tags,
                    file_name: format!("{}.{}", picked.name, extension(&picked.mime)),
                    mime: picked.mime,
                    bytes: picked.bytes,
                };
                self.attempt(
                    &key,
                    move |client| {
                        let draft = draft.clone();
                        async move { client.create_sticker(&space, draft).await.map(|_| ()) }
                    },
                    settled,
                );
            }
            Upload::EditSticker(sticker) => self.attempt(
                &key,
                move |client| {
                    let (name, description, tags) =
                        (name.clone(), description.clone(), tags.clone());
                    async move {
                        client
                            .edit_sticker(&space, &sticker, &name, &description, &tags)
                            .await
                    }
                },
                settled,
            ),
            Upload::Sound { picked, volume } => {
                let draft = SoundDraft {
                    name,
                    volume,
                    emoji,
                    mime: picked.mime,
                    bytes: picked.bytes,
                };
                self.attempt(
                    &key,
                    move |client| {
                        let draft = draft.clone();
                        async move { client.create_sound(&space, draft).await.map(|_| ()) }
                    },
                    settled,
                );
            }
            Upload::EditSound { id, volume } => self.attempt(
                &key,
                move |client| {
                    let (name, emoji) = (name.clone(), emoji.clone());
                    async move { client.edit_sound(&space, &id, &name, volume, emoji).await }
                },
                settled,
            ),
        }
    }

    pub fn ask_delete_sticker(&mut self, sticker: &StickerId) {
        let sticker = *sticker;
        self.confirm_delete(
            tr!("discord.admin.delete-sticker"),
            move |client, space| async move { client.delete_sticker(&space, &sticker).await },
            Chat::load_stickers,
        );
    }

    pub fn ask_delete_sound(&mut self, sound: &SoundId) {
        let sound = *sound;
        self.confirm_delete(
            tr!("discord.admin.delete-sound"),
            move |client, space| async move { client.delete_sound(&space, &sound).await },
            Chat::load_sounds,
        );
    }

    fn confirm_delete<F, Fut>(&mut self, title: Label, task: F, reload: fn(&mut Chat))
    where
        F: Fn(Client, SpaceId) -> Fut + Clone + 'static,
        Fut: Future<Output = discord_core::Result<()>> + Send + 'static,
    {
        let Some((key, space)) = self.admin_target() else {
            return;
        };
        self.confirm(
            Prompt {
                title: title.to_string(),
                body: tr!("discord.admin.delete-expression-body").to_string(),
                accept: tr!("discord.manage.delete").to_string(),
            },
            move |chat: &mut Chat| {
                let task = task.clone();
                chat.act(
                    &key,
                    move |client| task(client, space),
                    move |chat: &mut Chat, ()| reload(chat),
                );
            },
        );
    }
}

fn typed_emoji(text: &str) -> Option<Emoji> {
    match text.parse::<EmojiId>() {
        _ if text.is_empty() => None,
        Ok(id) => Some(Emoji {
            id: Some(id),
            name: String::new(),
            picture: None,
        }),
        Err(_) => Some(Emoji::unicode(text)),
    }
}

fn extension(mime: &str) -> &'static str {
    match mime {
        "image/gif" => "gif",
        "application/json" => "json",
        "audio/mpeg" => "mp3",
        "audio/ogg" => "ogg",
        _ => "png",
    }
}
