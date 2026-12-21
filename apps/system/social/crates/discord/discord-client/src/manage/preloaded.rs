use discord_core::{Folder, PrivacyChange, SpaceId, SpacePrivacy, Update};
use discord_state::State;
use discord_wire::{Preloaded, StringValue, UInt64Value};
use serde::Deserialize;
use serde_json::json;

use crate::client::Client;
use crate::error::{Error, Result};
use crate::session::Session;

const SETTINGS_PROTO: &str = "/users/@me/settings-proto/1";
const PRELOADED: u8 = 1;

#[derive(Deserialize)]
struct ProtoReply {
    settings: String,
}

async fn write_settings(
    session: &Session,
    patch: impl FnOnce(&State) -> Result<String>,
) -> Result<()> {
    let _writing = session.writing_settings().await;
    let settings = patch(&session.state())?;
    let reply: ProtoReply = session
        .rest()
        .patch(SETTINGS_PROTO)
        .json(json!({ "settings": settings }))
        .parse()
        .await?;
    let event = json!({
        "settings": { "type": PRELOADED, "proto": reply.settings },
        "partial": false,
    });
    session.absorb("USER_SETTINGS_PROTO_UPDATE", event.to_string().as_bytes())
}

fn unreadable_privacy() -> Error {
    Error::Unreadable("Discord sent privacy settings that could not be read".into())
}

impl Client {
    pub async fn arrange_folders(&self, folders: Vec<Folder>) -> discord_core::Result<()> {
        self.work(move |session| async move {
            let written = write_settings(&session, |state| {
                let written = state.guild_folders().arranged(&folders).ok_or_else(|| {
                    Error::Unreadable("a server folder id is not a number".into())
                })?;
                Ok(Preloaded::folders_patch(written))
            })
            .await;
            if written.is_err() {
                let held = session.state().guild_folders().folders();
                session.emit(Update::Folders(held));
            }
            written
        })
        .await
    }

    pub async fn edit_folder(
        &self,
        folder: &str,
        name: Option<String>,
        color: Option<u32>,
    ) -> discord_core::Result<()> {
        let folder = folder.to_owned();
        self.work(move |session| async move {
            write_settings(&session, |state| {
                let mut folders = state.guild_folders();
                let entry = folders
                    .folders
                    .iter_mut()
                    .find(|entry| {
                        entry
                            .id
                            .as_ref()
                            .is_some_and(|id| id.value.to_string() == folder)
                    })
                    .ok_or_else(|| Error::Missing(format!("folder {folder}")))?;
                entry.name = name
                    .map(|name| name.trim().to_owned())
                    .filter(|name| !name.is_empty())
                    .map(|value| StringValue { value });
                entry.color = color.map(|color| UInt64Value {
                    value: u64::from(color),
                });
                Ok(Preloaded::folders_patch(folders))
            })
            .await
        })
        .await
    }

    pub fn space_privacy(&self, space: &SpaceId) -> discord_core::Result<SpacePrivacy> {
        Ok(self
            .session()
            .state()
            .space_privacy(*space)
            .ok_or_else(unreadable_privacy)?)
    }

    pub async fn change_privacy(
        &self,
        space: &SpaceId,
        change: PrivacyChange,
    ) -> discord_core::Result<()> {
        let space = *space;
        self.work(move |session| async move {
            write_settings(&session, |state| {
                state
                    .privacy_patch(space, change)
                    .ok_or_else(unreadable_privacy)
            })
            .await
        })
        .await
    }
}
