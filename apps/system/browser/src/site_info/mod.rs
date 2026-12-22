mod view;

pub(crate) use view::{badge, blocked_popups, capturing, peek_badge, security_glyph, view};

use rikka_app::prelude::*;
use rikka_web::{Clear, ClearKinds, PermissionState, SitePermission};

use crate::permissions::{POPUPS, of_site, origin_of};
use crate::shell::Shell;
use browser_model::TabId;

pub(crate) const BADGE: &str = "rikka-browser-site-badge";
const PERMISSIONS: &str = "rikka-browser-site-permissions";
const CLEARING: &str = "rikka-browser-site-clearing";
pub(crate) const PEEK_BADGE: &str = "rikka-browser-peek-badge";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Clearing {
    #[default]
    Idle,
    Busy,
    Done,
    Failed,
}

#[derive(State)]
pub(crate) struct SiteInfo {
    certificate: Tracked<bool>,
    clearing: Tracked<Clearing>,
    permissions: Tracked<Vec<SitePermission>>,
}

impl SiteInfo {
    pub(crate) fn new() -> SiteInfo {
        SiteInfo {
            certificate: Tracked::new(false),
            clearing: Tracked::new(Clearing::Idle),
            permissions: Tracked::new(Vec::new()),
        }
    }

    pub(crate) fn certificate_open(&self) -> bool {
        *self.certificate
    }

    pub(crate) fn clearing(&self) -> Clearing {
        *self.clearing
    }

    pub(crate) fn permissions(&self) -> &[SitePermission] {
        &self.permissions
    }

    pub(crate) fn toggle_certificate(&mut self) {
        let open = !*self.certificate;
        self.certificate.set(open);
    }
}

impl std::fmt::Debug for SiteInfo {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SiteInfo")
            .field("clearing", &*self.clearing)
            .finish_non_exhaustive()
    }
}

impl Shell {
    pub(crate) fn show_site_info(&mut self, tab: TabId) {
        cancel(CLEARING);
        self.overlays.site.certificate.set(false);
        self.overlays.site.clearing.set(Clearing::Idle);
        let asked = self
            .model()
            .tab(tab)
            .and_then(|tab_entry| Some((tab_entry.profile, origin_of(&tab_entry.meta.url)?)));
        let Some((key, origin)) = asked else {
            self.overlays.site.permissions.set(Vec::new());
            return;
        };
        self.overlays.site.permissions.set(of_site(&[], &origin));
        let Some(runtime) = self.browser().running_engine(key) else {
            return;
        };
        spawn_keyed(
            PERMISSIONS,
            async move { runtime.permissions(key.partition()).await },
            move |shell: &mut Shell, kept: rikka_web::Result<Vec<SitePermission>>| match kept {
                Ok(kept) => shell.overlays.site.permissions.set(of_site(&kept, &origin)),
                Err(error) => tracing::warn!(%error, "failed to read site permissions"),
            },
        );
    }

    pub(crate) fn clear_site_data(&mut self, tab: TabId) {
        let Some((key, url)) = self
            .model()
            .tab(tab)
            .map(|tab_entry| (tab_entry.profile, (*tab_entry.meta.url).clone()))
        else {
            return;
        };
        let Some(site) = browser_pages::registrable_site(&url) else {
            return;
        };
        let runtime = match self.browser().engine(key) {
            Ok(runtime) => runtime,
            Err(error) => {
                tracing::warn!(%error, "failed to clear site data");
                return;
            }
        };
        self.overlays.site.clearing.set(Clearing::Busy);
        spawn_keyed(
            CLEARING,
            async move {
                let clear = Clear::new(ClearKinds::SITE_DATA)
                    .site(site)
                    .partition(key.partition());
                runtime.clear(clear).await
            },
            move |shell: &mut Shell, cleared: rikka_web::Result<()>| {
                shell.overlays.site.clearing.set(match cleared {
                    Ok(()) => Clearing::Done,
                    Err(error) => {
                        tracing::warn!(%error, "failed to clear site data");
                        Clearing::Failed
                    }
                });
            },
        );
    }

    fn allow_popups(&mut self, tab: TabId) {
        let Some((key, origin)) = self
            .model()
            .tab(tab)
            .and_then(|tab_entry| Some((tab_entry.profile, origin_of(&tab_entry.meta.url)?)))
        else {
            return;
        };
        self.browser().permit(
            key,
            &SitePermission {
                name: POPUPS.to_owned(),
                origin,
                state: PermissionState::Allow,
            },
        );
        self.open_popups(tab);
        self.show_site_info(tab);
    }

    fn open_popups(&mut self, tab: TabId) {
        if let Some(view) = self.view_of(tab) {
            view.open_blocked_popups();
        }
    }

    fn permit_site(&mut self, tab: TabId, at: usize, state: PermissionState) {
        let Some(key) = self.model().tab(tab).map(|tab_entry| tab_entry.profile) else {
            return;
        };
        let changed = self
            .overlays
            .site
            .permissions
            .get_mut(at)
            .map(|permission| {
                permission.state = state;
                permission.clone()
            });
        if let Some(permission) = changed {
            self.browser().permit(key, &permission);
        }
    }
}
