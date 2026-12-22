use rikka_app::prelude::*;
use rikka_web::{CookiePolicy, PermissionKind, PermissionState};
use rikka_widgets::column;

use crate::permissions;
use crate::sections::engine::{CHOICE, change, choice_field, current, title};
use crate::shell::Shell;

const DEFAULTS: [PermissionState; 2] = [PermissionState::Ask, PermissionState::Block];

fn cookies_name(policy: CookiePolicy) -> Label {
    match policy {
        CookiePolicy::RejectThirdParty => tr!("browser.protection.cookies-reject-third-party"),
        CookiePolicy::RejectAll => tr!("browser.protection.cookies-reject-all"),
        CookiePolicy::AcceptAll => tr!("browser.protection.cookies-accept-all"),
    }
}

pub(crate) fn section_view(shell: &Shell) -> Element {
    let settings = current(shell);
    let https_only = shell.browser().preferences().https_only();
    section(
        title(shell, tr!("browser.protection.title")),
        column! {
            field(
                tr!("browser.protection.blocking"),
                switch(settings.block_ads).on_toggle(|shell: &mut Shell, on: bool| {
                    change(shell, |settings| settings.block_ads = on);
                    shell.refresh_filters();
                }),
            );
            choice_field(
                tr!("browser.protection.cookies"),
                settings.cookies,
                cookies_name,
                |settings, policy| settings.cookies = policy,
            );
            field(
                tr!("browser.protection.https"),
                switch(https_only).on_toggle(|shell: &mut Shell, on: bool| {
                    shell.browser().preferences().set_https_only(on);
                    shell.browser().refresh_engines();
                }),
            );
        }
        .gap(Space::NORMAL)
        .fill_width(),
    )
    .any()
}

pub(crate) fn permissions_view(shell: &Shell) -> Element {
    let settings = current(shell);
    let rows = PermissionKind::ALL.map(|kind| {
        let chosen = settings.permission_default(kind);
        field(
            permissions::name(kind.name()),
            combo(DEFAULTS.iter().position(|state| *state == chosen))
                .options([
                    tr!("browser.protection.ask"),
                    tr!("browser.protection.block"),
                ])
                .on_select(move |shell: &mut Shell, at: usize| {
                    let blocked = DEFAULTS.get(at) == Some(&PermissionState::Block);
                    change(shell, |settings| settings.block_permission(kind, blocked));
                })
                .width(CHOICE),
        )
        .any()
    });
    page([section(
        title(shell, tr!("browser.protection.permissions")),
        column_of(rows).gap(Space::NORMAL).fill_width(),
    )])
    .any()
}
