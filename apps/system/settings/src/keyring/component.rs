use std::collections::BTreeMap;

use rikka_app::prelude::*;
use rikka_app_manifest::Localized;
use rikka_secrets::{
    Attributes, Change, ItemId, KeyringState, Secrets, Status, StoredItem, schema,
};
use rikka_widgets::{column, row};

use crate::following::following;
use crate::notice::notice;
use crate::page::Page;
use crate::pending::Pending;
use crate::session::Session;

const FOLLOWING: &str = "keyring-following";
const READING: &str = "keyring-reading";
const STATE: &str = "settings-keyring-state";
const ITEMS: &str = "settings-keyring-items";
const UNLOCK: &str = "settings-keyring-unlock";
const LOCKED_ITEMS: &str = "settings-keyring-locked-items";
const EMPTY: &str = "settings-keyring-empty";
const ITEM_LIST: &str = "settings-keyring-item-list";

const APPS: [(&str, &str); 10] = [
    (schema::LLM, "settings.keyring.app.llm"),
    (schema::MCP, "settings.keyring.app.mcp"),
    (schema::DISCORD, "settings.keyring.app.discord"),
    (schema::MUSIC, "settings.keyring.app.music"),
    (schema::PROTON, "settings.keyring.app.proton"),
    (schema::REMOTE, "settings.keyring.app.remote"),
    (schema::MINECRAFT, "settings.keyring.app.minecraft"),
    (schema::TWITTER, "settings.keyring.app.twitter"),
    (schema::PIXIV, "settings.keyring.app.pixiv"),
    (schema::BILIBILI, "settings.keyring.app.bilibili"),
];

#[derive(Clone, Debug, Default)]
pub(crate) struct SdkApps(BTreeMap<String, Localized>);

impl SdkApps {
    pub(crate) fn read() -> SdkApps {
        SdkApps(
            rikka_app_manifest::installed()
                .into_iter()
                .map(|manifest| (manifest.id().to_owned(), manifest.name().clone()))
                .collect(),
        )
    }
}

#[derive(Debug, Default)]
pub(crate) struct Keyring {
    status: Option<Status>,
    items: Vec<StoredItem>,
    apps: SdkApps,
    failure: Option<String>,
}

struct Read {
    status: Status,
    items: Vec<StoredItem>,
    apps: SdkApps,
}

impl Page for Keyring {
    fn opened(&mut self, _: &Pending, _: &Session) {
        self.read();
        stream_keyed(
            FOLLOWING,
            following(async { Secrets::shared().await?.changes().await }),
            |keyring: &mut Keyring, change: Result<Change, String>| match change {
                Ok(_) => keyring.read(),
                Err(reason) => {
                    motion::reshape();
                    keyring.failure = Some(reason);
                }
            },
        );
    }

    fn closed(&mut self) {
        cancel(FOLLOWING);
    }
}

impl Keyring {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    fn read(&mut self) {
        spawn_keyed(
            READING,
            async move {
                let secrets = Secrets::shared().await?;
                let status = secrets.keyring().status().await?;
                let mut items = secrets.items().await?;
                items.sort_by_key(|item| std::cmp::Reverse(item.modified));
                let apps = SdkApps::read();
                Ok(Read {
                    status,
                    items,
                    apps,
                })
            },
            |keyring: &mut Keyring, read: rikka_secrets::Result<Read>| match read {
                Ok(read) => {
                    motion::reshape();
                    keyring.status = Some(read.status);
                    keyring.items = read.items;
                    keyring.apps = read.apps;
                    keyring.failure = None;
                }
                Err(error) => {
                    motion::reshape();
                    keyring.failure = Some(error.to_string());
                }
            },
        );
    }

    fn unlock(&mut self) {
        spawn(
            async move { Secrets::shared().await?.unlock().await },
            |keyring: &mut Keyring, unlocked: rikka_secrets::Result<()>| match unlocked {
                Ok(()) | Err(rikka_secrets::Error::Dismissed) => keyring.read(),
                Err(error) => {
                    motion::reshape();
                    keyring.failure = Some(error.to_string());
                }
            },
        );
    }

    fn delete(&mut self, item: ItemId) {
        spawn(
            async move { Secrets::shared().await?.delete(&item).await },
            |keyring: &mut Keyring, deleted: rikka_secrets::Result<()>| match deleted {
                Ok(()) => keyring.read(),
                Err(error) => {
                    motion::reshape();
                    keyring.failure = Some(error.to_string());
                }
            },
        );
    }
}

pub(crate) fn view(keyring: &Keyring) -> impl View {
    column! {
        keyring.failure.as_deref().map(|reason| {
            notice(
                MaterialSymbol::CLOUD_OFF,
                palette().warning,
                tr!("settings.keyring.unavailable", reason = reason),
            )
        });
        if let Some(status) = &keyring.status {
            motion::unfold(STATE, section(tr!("settings.keyring.keyring"), state(status)));
            motion::unfold(ITEMS, section(tr!("settings.keyring.items"), items(status, &keyring.items, &keyring.apps)));
        }
    }
    .gap(Space::ROOMY)
}

fn state(status: &Status) -> impl View {
    let locked = matches!(
        status.state,
        KeyringState::Locked | KeyringState::Refused | KeyringState::Absent
    );
    column! {
        field(
            tr!("settings.keyring.state"),
            motion::roll(
                state_named(status.state).to_string(),
                text(state_named(status.state)).label().align(TextAlign::End),
            ),
        );
        field(
            tr!("settings.keyring.auto-unlock"),
            text(match status.auto_unlock {
                true => tr!("settings.keyring.auto-unlock-on"),
                false => tr!("settings.keyring.auto-unlock-off"),
            })
            .label()
            .align(TextAlign::End),
        );
        text(tr!("settings.keyring.auto-unlock-hint")).caption().muted();
        if locked {
            motion::unfold(
                UNLOCK,
                button(tr!("settings.keyring.unlock"))
                    .primary()
                    .on_press(Keyring::unlock)
                    .align_self(Align::Start),
            );
        }
    }
    .gap(Space::SNUG)
}

fn items(status: &Status, items: &[StoredItem], apps: &SdkApps) -> Element {
    if status.state != KeyringState::Unlocked {
        return motion::swap(
            LOCKED_ITEMS,
            text(tr!("settings.keyring.locked-items")).caption().muted(),
        );
    }
    if items.is_empty() {
        return motion::swap(EMPTY, text(tr!("settings.keyring.empty")).caption().muted());
    }
    column_of(
        items.iter().map(|stored| {
            motion::unfold((stored.label.as_str(), stored.modified), item(stored, apps))
        }),
    )
    .gap(Space::SNUG)
    .build()
    .keyed(ITEM_LIST)
    .transition(fade())
}

fn item(stored: &StoredItem, apps: &SdkApps) -> impl View {
    let id = stored.id.clone();
    let modified = i64::try_from(stored.modified)
        .ok()
        .filter(|seconds| *seconds > 0)
        .map(rikka_format::format_timestamp)
        .unwrap_or_default();
    let app = app_named(&stored.attributes, apps).to_string();
    row! {
        column! {
            text(Label::from(stored.label.as_str())).label();
            text(tr!(
                "settings.keyring.owner",
                app = app.as_str(),
                date = modified.as_str()
            ))
            .caption()
            .muted()
        }
        .gap(Space::TIGHT)
        .grow(1.0);
        button(icon(MaterialSymbol::DELETE))
            .ghost()
            .small()
            .icon_only()
            .on_press(move |keyring: &mut Keyring| keyring.delete(id.clone()))
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
}

fn state_named(state: KeyringState) -> Label {
    match state {
        KeyringState::Absent => tr!("settings.keyring.state-absent"),
        KeyringState::Locked => tr!("settings.keyring.state-locked"),
        KeyringState::Refused => tr!("settings.keyring.state-refused"),
        KeyringState::Unlocked => tr!("settings.keyring.state-unlocked"),
    }
}

pub(crate) fn app_named(attributes: &Attributes, apps: &SdkApps) -> Label {
    let owner = attributes.get(schema::ATTRIBUTE).map(String::as_str);
    if owner == Some(schema::APP)
        && let Some(id) = attributes.get(schema::APP_ID)
    {
        let language = rikka_i18n::current_locale().to_string();
        return match apps.0.get(id) {
            Some(name) => Label::from(name.for_language(&language)),
            None => Label::from(id),
        };
    }
    match APPS.iter().find(|(known, _)| Some(*known) == owner) {
        Some((_, key)) => Label::translated(key),
        None => tr!("settings.keyring.app.other"),
    }
}
