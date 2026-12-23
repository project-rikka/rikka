use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use browser_store::{ProfileId, SiteZoom};
use rikka_app::prelude::*;
use rikka_web::{Partition, PermissionState, Runtime, SitePermission};
use rikka_widgets::{column, row};

use crate::browser::Browser;
use crate::internal::status::Status;
use crate::permissions::{choice, name};
use crate::shell::Shell;
use browser_model::ProfileKey;

const LOAD: &str = "rikka-browser-sites";

#[derive(Clone, Debug, Default, PartialEq)]
struct Site {
    host: String,
    permissions: Vec<SitePermission>,
    zoom: Option<f64>,
}

#[derive(State)]
pub(crate) struct SitesPage {
    #[untracked]
    profile: Option<ProfileId>,
    sites: Tracked<Arc<Vec<Site>>>,
    status: Tracked<Status>,
}

impl SitesPage {
    pub(crate) fn new() -> SitesPage {
        SitesPage {
            profile: None,
            sites: Tracked::new(Arc::new(Vec::new())),
            status: Tracked::new(Status::Waiting),
        }
    }

    pub(crate) fn open(&mut self, browser: &Browser, profile: Option<ProfileId>) {
        self.profile = profile;
        let Some(profile) = profile else {
            self.status.set(Status::Ready);
            return;
        };
        let runtime = match browser.engine(ProfileKey::Persistent(profile)) {
            Ok(runtime) => runtime,
            Err(error) => {
                tracing::warn!(%error, "failed to read site permissions");
                self.status.set(Status::Failed);
                return;
            }
        };
        let store = browser.store();
        spawn_blocking_keyed(
            LOAD,
            move || {
                store.flush()?;
                store.zooms(profile)
            },
            move |page: &mut SitesPage, zooms: browser_store::Result<Vec<SiteZoom>>| match zooms {
                Ok(zooms) => page.read_permissions(runtime.clone(), zooms),
                Err(error) => {
                    tracing::warn!(%error, "failed to read site zooms");
                    page.status.set(Status::Failed);
                }
            },
        );
    }

    fn read_permissions(&mut self, runtime: Runtime, zooms: Vec<SiteZoom>) {
        spawn_keyed(
            LOAD,
            async move { runtime.permissions(Partition::Regular).await },
            move |page: &mut SitesPage, kept: rikka_web::Result<Vec<SitePermission>>| match kept {
                Ok(kept) => {
                    page.sites.set(Arc::new(sites(kept, zooms.clone())));
                    page.status.set(Status::Ready);
                }
                Err(error) => {
                    tracing::warn!(%error, "failed to read site permissions");
                    page.status.set(Status::Failed);
                }
            },
        );
    }
}

fn sites(kept: Vec<SitePermission>, zooms: Vec<SiteZoom>) -> Vec<Site> {
    let mut by_host: BTreeMap<String, Site> = BTreeMap::new();
    let decided = kept
        .into_iter()
        .filter(|permission| permission.state != PermissionState::Ask);
    for permission in decided {
        let host = crate::address::display_address(&permission.origin).host;
        by_host
            .entry(host)
            .or_default()
            .permissions
            .push(permission);
    }
    for SiteZoom { host, zoom } in zooms {
        by_host.entry(host).or_default().zoom = Some(zoom);
    }
    by_host
        .into_iter()
        .map(|(host, site)| Site { host, ..site })
        .collect()
}

impl std::fmt::Debug for SitesPage {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SitesPage")
            .field("sites", &self.sites.len())
            .finish_non_exhaustive()
    }
}

impl Shell {
    fn sites_changed(&mut self) {
        let (browser, profile) = (Rc::clone(self.browser()), self.persistent_profile());
        self.pages_mut().sites.open(&browser, profile);
    }

    fn permit_origin(&mut self, permission: &SitePermission, state: PermissionState) {
        if let Some(profile) = self.persistent_profile() {
            let permission = SitePermission {
                state,
                ..permission.clone()
            };
            self.browser()
                .permit(ProfileKey::Persistent(profile), &permission);
        }
    }

    fn forget_zoom(&mut self, host: &str) {
        if let Some(profile) = self.persistent_profile() {
            self.browser().edit().zooms.set(profile, host, None);
            self.browser().store().clear_zoom(profile, host);
            self.refit_zoom();
        }
    }

    fn reset_site(&mut self, site: &Site) {
        self.forget_zoom(&site.host);
        for permission in &site.permissions {
            self.permit_origin(permission, PermissionState::Ask);
        }
        self.sites_changed();
    }
}

fn origin_label(origin: &str, host: &str) -> Option<String> {
    (origin.strip_prefix("https://") != Some(host)).then(|| origin.to_owned())
}

fn permission_row(permission: &SitePermission, host: &str) -> Element {
    let changed = permission.clone();
    field(
        name(&permission.name),
        row! {
            origin_label(&permission.origin, host)
                .map(|origin| text(origin).caption().muted().no_wrap().shrink(1.0).min_width(0.0));
            choice(permission.state, move |shell: &mut Shell, state| {
                shell.permit_origin(&changed, state);
                shell.sites_changed();
            });
        }
        .gap(Space::SNUG)
        .align_items(Align::Center),
    )
    .any()
}

fn site_card(site: &Site) -> Element {
    let zoom = site.zoom.map(|zoom| {
        let host = site.host.clone();
        motion::unfold(
            "zoom",
            field(
                tr!(
                    "browser.site.zoom",
                    percent = &format!("{:.0}", zoom * 100.0)
                ),
                button(text(tr!("browser.site.reset")))
                    .secondary()
                    .small()
                    .on_press(move |shell: &mut Shell| {
                        shell.forget_zoom(&host);
                        shell.sites_changed();
                    }),
            ),
        )
    });
    let reset = site.clone();
    let permissions = site.permissions.iter().map(|permission| {
        motion::unfold(
            (permission.name.clone(), permission.origin.clone()),
            permission_row(permission, &site.host),
        )
    });
    section(
        site.host.clone(),
        column! {
            column_of(permissions).gap(Space::TIGHT).fill_width();
            zoom;
            row! {
                button(text(tr!("browser.sites.reset")))
                    .secondary()
                    .small()
                    .on_press(move |shell: &mut Shell| shell.reset_site(&reset));
            };
        }
        .gap(Space::TIGHT)
        .fill_width(),
    )
    .any()
}

pub(crate) fn view(shell: &Shell) -> Element {
    let entry = &shell.pages().sites;
    if entry.profile.is_none() {
        return status_page(MaterialSymbol::TUNE, tr!("browser.sites.private")).any();
    }
    match (*entry.status, entry.sites.is_empty()) {
        (Status::Failed, _) => motion::swap(
            "failed",
            status_page(MaterialSymbol::WARNING, tr!("browser.sites.unreadable")),
        ),
        (Status::Waiting, true) => motion::swap(
            "waiting",
            container(spinner().extent(Length::px(20.0)))
                .center()
                .fill(),
        ),
        (_, true) => motion::swap(
            "empty",
            status_page(MaterialSymbol::TUNE, tr!("browser.sites.empty")),
        ),
        (_, false) => {
            motion::swap(
                "list",
                page(entry.sites.iter().map(|site| {
                    motion::unfold(site.host.clone(), animated_position(site_card(site)))
                })),
            )
        }
    }
}
