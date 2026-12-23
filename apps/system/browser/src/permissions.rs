use browser_model::ProfileKey;
use browser_pages::Origin;
use rikka_app::prelude::*;
use rikka_web::{PermissionKind, PermissionState, SitePermission};

use crate::browser::Browser;
use crate::shell::Shell;

pub(crate) const POPUPS: &str = "popups";
const CLIPBOARD: &str = "clipboard";
const PROTECTED_MEDIA: &str = "protected-media-identifier";
const STORAGE_ACCESS: &str = "storage-access";
const CHOICE: f32 = 120.0;
const STATES: [PermissionState; 3] = [
    PermissionState::Ask,
    PermissionState::Allow,
    PermissionState::Block,
];

impl Browser {
    pub(crate) fn permit(&self, key: ProfileKey, permission: &SitePermission) {
        match self.engine(key) {
            Ok(runtime) => runtime.set_permission(
                key.partition(),
                permission.name.clone(),
                permission.origin.clone(),
                Some(permission.state).filter(|state| *state != PermissionState::Ask),
            ),
            Err(error) => tracing::warn!(%error, "failed to change site permission"),
        }
    }
}

pub(crate) fn name(permission: &str) -> Label {
    match (PermissionKind::from_name(permission), permission) {
        (Some(PermissionKind::Location), _) => tr!("browser.site.location"),
        (Some(PermissionKind::Camera), _) => tr!("browser.site.camera"),
        (Some(PermissionKind::Microphone), _) => tr!("browser.site.microphone"),
        (Some(PermissionKind::Notifications), _) => tr!("browser.site.notifications"),
        (None, CLIPBOARD) => tr!("browser.site.clipboard"),
        (None, STORAGE_ACCESS) => tr!("browser.site.storage-access"),
        (None, PROTECTED_MEDIA) => tr!("browser.site.protected-media"),
        (None, POPUPS) => tr!("browser.site.popups"),
        (None, other) => Label::from(other.replace('-', " ")),
    }
}

pub(crate) fn symbol(permission: &str) -> MaterialSymbol {
    match (PermissionKind::from_name(permission), permission) {
        (Some(PermissionKind::Location), _) => MaterialSymbol::LOCATION_ON,
        (Some(PermissionKind::Camera), _) => MaterialSymbol::VIDEOCAM,
        (Some(PermissionKind::Microphone), _) => MaterialSymbol::MIC,
        (Some(PermissionKind::Notifications), _) => MaterialSymbol::NOTIFICATIONS,
        (None, CLIPBOARD) => MaterialSymbol::CONTENT_PASTE,
        (None, STORAGE_ACCESS) => MaterialSymbol::COOKIE,
        (None, PROTECTED_MEDIA) => MaterialSymbol::LOCK,
        (None, POPUPS) => MaterialSymbol::WEB_ASSET,
        (None, _) => MaterialSymbol::DEVICES,
    }
}

pub(crate) fn of_site(kept: &[SitePermission], origin: &str) -> Vec<SitePermission> {
    let state_of = |name: &str| {
        kept.iter()
            .find(|permission| permission.name == name && permission.origin == origin)
            .map_or(PermissionState::Ask, |permission| permission.state)
    };
    let usual = PermissionKind::ALL.map(PermissionKind::name);
    let further = kept
        .iter()
        .filter(|permission| {
            permission.origin == origin
                && permission.state != PermissionState::Ask
                && !usual.contains(&permission.name.as_str())
        })
        .cloned();
    usual
        .into_iter()
        .map(|name| SitePermission {
            name: name.to_owned(),
            origin: origin.to_owned(),
            state: state_of(name),
        })
        .chain(further)
        .collect()
}

pub(crate) fn origin_of(url: &str) -> Option<String> {
    Origin::parse(url).map(|origin| origin.to_string())
}

pub(crate) fn choice(
    state: PermissionState,
    choose: impl Fn(&mut Shell, PermissionState) + 'static,
) -> impl View {
    combo(STATES.iter().position(|candidate| *candidate == state))
        .options([
            tr!("browser.site.ask"),
            tr!("browser.site.allow"),
            tr!("browser.site.block"),
        ])
        .on_select(move |shell: &mut Shell, at: usize| {
            if let Some(state) = STATES.get(at) {
                choose(shell, *state);
            }
        })
        .width(CHOICE)
}
