use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::time::Duration;

use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender};
use rikka_app::WindowShape;
use rikka_app::prelude::*;
use social_kit::{Address, Opening, Saves, Signing, ViewId};
use social_surface::{Opener, Request, Room, Surface, Translations};
use social_workspace::{
    Half, Held, Layouts, Opened, PaneId, Pick, SeatId, SeatOrder, Shown, Side, Trail, Tree,
    Workspace,
};

use crate::finder::Finder;
use crate::mpris::Broadcasts;

const SAVING: &str = "social-save-layouts";
const SAVE_PAUSE: Duration = Duration::from_secs(1);
pub(crate) const RAIL: f32 = 72.0;
pub(crate) const CAPTION: f32 = 40.0;
pub(crate) const HEADER: f32 = 40.0;
pub(crate) const GUTTER: f32 = 6.0;

#[derive(Debug, Default)]
pub(crate) struct Scrolls {
    pub(crate) inbox: Place,
    pub(crate) alerts: Place,
    pub(crate) saved: Place,
}

#[derive(Debug)]
pub(crate) struct Pane {
    pub(crate) trail: Trail,
    pub(crate) scrolls: Scrolls,
}

impl Pane {
    fn new(shown: Shown) -> Pane {
        Pane {
            trail: Trail::new(shown),
            scrolls: Scrolls::default(),
        }
    }

    pub(crate) fn shown(&self) -> &Shown {
        self.trail.shown()
    }

    fn rooms(&self, shown: Size) -> impl Iterator<Item = (Held, Room)> + '_ {
        let showing = self.trail.shown().held();
        self.trail
            .held()
            .map(move |held| match Some(held) == showing {
                true => (held, Room::Shown(shown)),
                false => (held, Room::Hidden),
            })
    }
}

#[derive(State)]
pub(crate) struct Social {
    #[state]
    pub(crate) services: Vec<Box<dyn Surface>>,
    #[untracked]
    pub(crate) opener: Opener,
    #[untracked]
    requests: Option<UnboundedReceiver<Request>>,
    #[untracked]
    pub(crate) layouts: Layouts,
    #[untracked]
    pub(crate) saves: Saves,
    pub(crate) saved: Revision,
    pub(crate) workspace: Tracked<Workspace>,
    pub(crate) panes: Tracked<BTreeMap<PaneId, Pane>>,
    pub(crate) detached: Tracked<BTreeSet<PaneId>>,
    #[untracked]
    pub(crate) satellites: BTreeMap<PaneId, UnboundedSender<()>>,
    #[untracked]
    pub(crate) satellite_sizes: BTreeMap<PaneId, Size>,
    #[untracked]
    size: Size,
    pub(crate) read_alerts: Revision,
    pub(crate) fresh_alerts: Tracked<HashSet<String>>,
    #[untracked]
    pub(crate) watching_alerts: bool,
    pub(crate) quiet: Tracked<bool>,
    pub(crate) guests: Tracked<BTreeSet<&'static str>>,
    pub(crate) seats: Tracked<SeatOrder>,
    #[untracked]
    focused_before: Option<PaneId>,
    #[untracked]
    pub(crate) translations: Translations,
    #[untracked]
    pub(crate) broadcasts: Broadcasts,
    #[state]
    pub(crate) finder: Finder,
}

impl Social {
    pub(crate) fn new(
        services: Vec<Box<dyn Surface>>,
        opener: Opener,
        requests: UnboundedReceiver<Request>,
        layouts: Layouts,
        saves: Saves,
        translations: Translations,
    ) -> Social {
        let workspace = Workspace::new();
        let first = workspace.focus();
        let guests = services
            .iter()
            .map(|surface| surface.service())
            .filter(|service| {
                service.signing == Signing::Optional && layouts.has_guest(service.slug)
            })
            .map(|service| service.slug)
            .collect();
        Social {
            services,
            opener,
            requests: Some(requests),
            read_alerts: Revision::new(),
            fresh_alerts: Tracked::new(HashSet::new()),
            watching_alerts: false,
            quiet: Tracked::new(layouts.is_quiet()),
            guests: Tracked::new(guests),
            seats: Tracked::new(layouts.seats().clone()),
            layouts,
            saves,
            saved: Revision::new(),
            workspace: Tracked::new(workspace),
            panes: Tracked::new(BTreeMap::from([(first, Pane::new(Shown::Start))])),
            detached: Tracked::new(BTreeSet::new()),
            satellites: BTreeMap::new(),
            satellite_sizes: BTreeMap::new(),
            size: Size::new(crate::WIDTH, crate::HEIGHT),
            focused_before: None,
            translations,
            broadcasts: Broadcasts::new(),
            finder: Finder::new(),
        }
    }

    pub(crate) fn surface(&self, service: &str) -> Option<&dyn Surface> {
        self.services
            .iter()
            .find(|surface| surface.service().slug == service)
            .map(|surface| &**surface)
    }

    pub(crate) fn surface_mut(&mut self, service: &str) -> Option<&mut Box<dyn Surface>> {
        self.services
            .iter_mut()
            .find(|surface| surface.service().slug == service)
    }

    pub(crate) fn focus(&self) -> PaneId {
        self.workspace.focus()
    }

    pub(crate) fn shown(&self, pane: PaneId) -> Shown {
        self.panes
            .get(&pane)
            .map_or(Shown::Start, |pane| pane.shown().clone())
    }

    pub(crate) fn start(&mut self) {
        let quiet = *self.quiet;
        for surface in &mut self.services {
            surface.start();
            surface.quiet(quiet);
        }
        if let Some(requests) = self.requests.take() {
            stream(requests, Social::request);
        }
        let last = self.layouts.last().cloned();
        match last.and_then(|tree| self.arrange(&tree).then_some(())) {
            Some(()) => {}
            None => self.arrange_default(),
        }
    }

    fn request(&mut self, request: Request) {
        match request {
            Request::Open { service, opening } => {
                let pane = self.focus();
                self.open_service(pane, service, opening);
            }
            Request::Follow(url) => self.follow(&url, false),
            Request::PlaybackChanged(service) => self.playback_changed(service),
        }
    }

    fn arrange_default(&mut self) {
        let pane = self.focus();
        let first = self
            .services
            .iter()
            .find(|surface| {
                surface
                    .presences()
                    .iter()
                    .any(|presence| presence.account.is_some())
            })
            .map(|surface| surface.service().slug);
        match first {
            Some(service) => self.open_service(pane, service, Opening::Account(None)),
            None => self.show(pane, Shown::Start),
        }
    }

    fn arrange(&mut self, tree: &Tree<Opened>) -> bool {
        let mut workspace = (*self.workspace).clone();
        let Some(panes) = workspace.arrange(tree) else {
            return false;
        };
        let openings: Vec<(PaneId, Opened)> = panes
            .into_iter()
            .map(|(pane, opened)| (pane, opened.clone()))
            .collect();
        self.close_everything();
        self.workspace.set(workspace);
        for (pane, opened) in openings {
            let shown = match opened {
                Opened::Service { service, address } => {
                    let Some(service) =
                        self.surface(&service).map(|surface| surface.service().slug)
                    else {
                        self.panes.insert(pane, Pane::new(Shown::Start));
                        continue;
                    };
                    let opening = match address {
                        Some(address) => Opening::Address(address),
                        None => Opening::Account(None),
                    };
                    let view = ViewId::next();
                    if let Some(surface) = self.surface_mut(service) {
                        surface.open(view, opening);
                    }
                    Shown::Service { service, view }
                }
                Opened::Start => Shown::Start,
                Opened::Inbox => Shown::Inbox(None),
                Opened::Alerts => Shown::Alerts,
                Opened::Saved => Shown::Saved,
                Opened::Settings => Shown::Settings,
            };
            self.panes.insert(pane, Pane::new(shown));
        }
        self.reshaped();
        true
    }

    fn close_everything(&mut self) {
        let docked: Vec<PaneId> = self
            .panes
            .keys()
            .copied()
            .filter(|pane| !self.is_detached(*pane))
            .collect();
        for pane in docked {
            self.forget_pane(pane);
        }
    }

    fn close_views(&mut self, closed: impl IntoIterator<Item = Held>) {
        for held in closed {
            if let Some(surface) = self.surface_mut(held.service) {
                surface.close(held.view);
            }
        }
    }

    fn tree(&self) -> Tree<Opened> {
        self.workspace.tree().map(|pane| self.opened(*pane))
    }

    fn opened(&self, pane: PaneId) -> Opened {
        match self.shown(pane) {
            Shown::Service { service, view } => Opened::Service {
                service: service.to_owned(),
                address: self
                    .surface(service)
                    .and_then(|surface| surface.address(view)),
            },
            Shown::Inbox(_) => Opened::Inbox,
            Shown::Alerts => Opened::Alerts,
            Shown::Saved => Opened::Saved,
            Shown::Settings => Opened::Settings,
            Shown::Start => Opened::Start,
        }
    }

    pub(crate) fn save_soon(&mut self) {
        unscoped(|| {
            after_keyed(SAVING, SAVE_PAUSE, |social: &mut Social| {
                social.save_layouts();
                skip_view();
            });
        });
    }

    fn save_layouts(&mut self) {
        let tree = self.tree();
        self.layouts.remember(tree);
        if let Err(error) = self.layouts.save() {
            tracing::warn!("failed to save social layouts: {error}");
        }
    }

    pub(crate) fn show(&mut self, pane: PaneId, shown: Shown) {
        let Some(entry) = self.panes.get_mut(&pane) else {
            return;
        };
        let Some(closed) = entry.trail.show(shown) else {
            return;
        };
        let shown = entry.shown().clone();
        self.close_views(closed);
        self.arrived(pane, &shown);
    }

    fn arrived(&mut self, pane: PaneId, shown: &Shown) {
        match shown {
            Shown::Saved => self.refresh_saves(),
            Shown::Start
            | Shown::Service { .. }
            | Shown::Inbox(_)
            | Shown::Alerts
            | Shown::Settings => {}
        }
        self.focus_on(pane);
        self.reshaped();
        self.save_soon();
    }

    pub(crate) fn show_place(&mut self, shown: Shown, beside: bool) {
        let pane = self.placement(beside);
        self.show(pane, shown);
    }

    pub(crate) fn open_service(&mut self, pane: PaneId, service: &'static str, opening: Opening) {
        let Some(view) = self.kept_view(pane, service, &opening) else {
            let view = ViewId::next();
            if let Some(surface) = self.surface_mut(service) {
                surface.open(view, opening);
            }
            self.show(pane, Shown::Service { service, view });
            return;
        };
        let shown = Shown::Service { service, view };
        let showing = self.shown(pane) == shown;
        let leads_elsewhere = matches!(opening, Opening::Address(_));
        if (showing || leads_elsewhere)
            && let Some(surface) = self.surface_mut(service)
        {
            surface.open(view, opening);
        }
        match showing {
            true => {
                self.focus_on(pane);
                self.save_soon();
            }
            false => self.show(pane, shown),
        }
    }

    fn kept_view(&self, pane: PaneId, service: &str, opening: &Opening) -> Option<ViewId> {
        let account = match opening {
            Opening::Account(account) => account.as_deref(),
            Opening::Address(address) => address.account.as_deref(),
            Opening::Thread { .. } | Opening::SignIn => return None,
        };
        let surface = self.surface(service)?;
        self.panes.get(&pane)?.trail.find(service, |view| {
            account.is_none() || surface.account(view).as_deref() == account
        })
    }

    pub(crate) fn open_address(&mut self, service: &'static str, address: Address, beside: bool) {
        let pane = self.placement(beside);
        self.open_service(pane, service, Opening::Address(address));
    }

    pub(crate) fn open_account(
        &mut self,
        service: &'static str,
        account: Option<String>,
        beside: bool,
    ) {
        let pane = self.placement(beside);
        self.open_service(pane, service, Opening::Account(account));
    }

    pub(crate) fn sign_in(&mut self, service: &'static str) {
        let pane = self.focus();
        self.open_service(pane, service, Opening::SignIn);
    }

    pub(crate) fn follow(&mut self, url: &str, beside: bool) {
        let claimed = self
            .services
            .iter()
            .find(|surface| surface.claims(url))
            .map(|surface| surface.service().slug);
        match claimed {
            Some(service) => self.open_address(service, Address::new(None, url), beside),
            None => {
                if let Err(error) = rikka_open::open_link(url) {
                    tracing::warn!("failed to open link: {error}");
                }
                skip_view();
            }
        }
    }

    pub(crate) fn placement(&mut self, beside: bool) -> PaneId {
        let focus = self.focus();
        if !beside {
            return focus;
        }
        if let Some(other) = self
            .focused_before
            .filter(|other| *other != focus && self.workspace.holds(*other))
            .or_else(|| {
                self.workspace
                    .panes()
                    .into_iter()
                    .find(|pane| *pane != focus)
            })
        {
            return other;
        }
        self.split(focus, Side::Right).unwrap_or(focus)
    }

    pub(crate) fn pick(
        &mut self,
        pane: PaneId,
        service: &'static str,
        account: String,
        id: String,
    ) {
        let Shown::Inbox(old) = self.shown(pane) else {
            return;
        };
        if old.is_some_and(|old| old.service == service && old.account == account && old.id == id) {
            return;
        }
        let view = ViewId::next();
        if let Some(surface) = self.surface_mut(service) {
            surface.open(
                view,
                Opening::Thread {
                    account: account.clone(),
                    id: id.clone(),
                },
            );
        }
        let picked = Pick {
            service,
            account,
            id,
            view,
        };
        let replaced = match self.panes.get_mut(&pane) {
            Some(entry) => entry.trail.pick(picked),
            None => Some(picked.held()),
        };
        self.close_views(replaced);
        self.focus_on(pane);
        self.reshaped();
    }

    pub(crate) fn can_go_back(&self, pane: PaneId) -> bool {
        let Some(entry) = self.panes.get(&pane) else {
            return false;
        };
        let inner = match entry.shown() {
            Shown::Service { service, view } => self
                .surface(service)
                .is_some_and(|surface| surface.can_go_back(*view)),
            _ => false,
        };
        inner || entry.trail.can_go_back()
    }

    pub(crate) fn back(&mut self, pane: PaneId) {
        self.focus_on(pane);
        if let Shown::Service { service, view } = self.shown(pane)
            && self
                .surface(service)
                .is_some_and(|surface| surface.can_go_back(view))
        {
            if let Some(surface) = self.surface_mut(service) {
                surface.back(view);
            }
            self.save_soon();
            return;
        }
        let Some(entry) = self.panes.get_mut(&pane) else {
            return;
        };
        let Some(closed) = entry.trail.back() else {
            return;
        };
        let shown = entry.shown().clone();
        self.close_views(closed);
        self.arrived(pane, &shown);
    }

    pub(crate) fn split(&mut self, pane: PaneId, side: Side) -> Option<PaneId> {
        let made = self.workspace.split(pane, side)?;
        with_animation(Motion::Standard, || {
            self.panes.insert(made, Pane::new(Shown::Start));
        });
        self.focused_before = Some(pane);
        self.reshaped();
        self.save_soon();
        Some(made)
    }

    pub(crate) fn split_from(&mut self, pane: PaneId, side: Side) {
        self.split(pane, side);
    }

    pub(crate) fn close_pane(&mut self, pane: PaneId) {
        motion::reshape();
        if !self.workspace.close(pane) {
            return;
        }
        self.forget_pane(pane);
        self.reshaped();
        self.save_soon();
    }

    pub(crate) fn forget_pane(&mut self, pane: PaneId) {
        self.satellite_sizes.remove(&pane);
        if let Some(closed) = self.panes.remove(&pane) {
            self.close_views(closed.trail.held());
        }
    }

    pub(crate) fn detach(&mut self, pane: PaneId) -> bool {
        motion::reshape();
        if !self.workspace.close(pane) {
            return false;
        }
        self.detached.insert(pane);
        self.reshaped();
        self.save_soon();
        true
    }

    pub(crate) fn is_detached(&self, pane: PaneId) -> bool {
        self.detached.contains(&pane)
    }

    pub(crate) fn is_split(&self) -> bool {
        self.workspace.panes().len() > 1
    }

    fn header_height(&self, pane: PaneId) -> f32 {
        match self.is_detached(pane) || self.is_split() {
            true => HEADER,
            false => 0.0,
        }
    }

    pub(crate) fn satellite_shaped(&mut self, pane: PaneId, size: Size) {
        self.satellite_sizes.insert(pane, size);
        self.reshaped();
    }

    pub(crate) fn pane_title(&self, pane: PaneId) -> String {
        match self.shown(pane) {
            shown @ (Shown::Service { .. } | Shown::Inbox(Some(_))) => shown
                .held()
                .and_then(|held| Some(self.surface(held.service)?.title(held.view)))
                .unwrap_or_default(),
            Shown::Inbox(None) => tr!("social.places.inbox").to_string(),
            Shown::Alerts => tr!("social.places.alerts").to_string(),
            Shown::Saved => tr!("social.places.saved").to_string(),
            Shown::Settings => tr!("social.places.settings").to_string(),
            Shown::Start => tr!("social.places.start").to_string(),
        }
    }

    pub(crate) fn focus_on(&mut self, pane: PaneId) -> bool {
        let before = self.focus();
        if before == pane || !self.workspace.focus_on(pane) {
            return false;
        }
        self.focused_before = Some(before);
        true
    }

    pub(crate) fn pressed(&mut self, pane: PaneId) {
        if !self.focus_on(pane) {
            skip_view();
        }
    }

    pub(crate) fn move_focus(&mut self, direction: social_workspace::Direction) {
        let focus = self.focus();
        if let Some(next) = self.workspace.neighbour(focus, direction) {
            self.focus_on(next);
        }
    }

    pub(crate) fn set_ratio(&mut self, path: &[Half], ratio: f32) {
        self.workspace.set_ratio(path, ratio);
        self.reshaped();
        self.save_soon();
    }

    pub(crate) fn shaped(&mut self, shape: WindowShape) {
        self.size = shape.size;
        if !shape.fullscreen {
            for surface in &mut self.services {
                if surface.takes_over().is_some() {
                    surface.windowed();
                }
            }
        }
        self.reshaped();
    }

    pub(crate) fn reshaped(&mut self) {
        self.watch_alerts();
        let width = (self.size.width - RAIL).max(0.0);
        let height = (self.size.height - CAPTION).max(0.0);
        let extents = self
            .workspace
            .extents(width, height, GUTTER)
            .into_iter()
            .chain(
                self.satellite_sizes
                    .iter()
                    .map(|(pane, size)| (*pane, size.width, size.height - CAPTION)),
            );
        let mut fitted: Vec<(Held, Room)> = Vec::new();
        for (pane, width, height) in extents {
            let room = Size::new(width, (height - self.header_height(pane)).max(0.0));
            if let Some(entry) = self.panes.get(&pane) {
                fitted.extend(entry.rooms(room));
            }
        }
        if let Some(held) = self.takes_over() {
            fitted.push((held, Room::Shown(self.size)));
        }
        for (pane, size) in &self.satellite_sizes {
            if let Some(held) = self.takes_over_in(*pane) {
                fitted.push((held, Room::Shown(*size)));
            }
        }
        for (held, room) in fitted {
            if let Some(surface) = self.surface_mut(held.service) {
                surface.arrange(held.view, room);
            }
        }
    }

    fn taking_over(&self) -> Option<Held> {
        self.services.iter().find_map(|surface| {
            surface.takes_over().map(|view| Held {
                service: surface.service().slug,
                view,
            })
        })
    }

    fn pane_of(&self, held: Held) -> Option<PaneId> {
        self.panes
            .iter()
            .find(|(_, entry)| entry.trail.held().any(|kept| kept == held))
            .map(|(pane, _)| *pane)
    }

    pub(crate) fn takes_over(&self) -> Option<Held> {
        self.taking_over().filter(|held| {
            self.pane_of(*held)
                .is_some_and(|pane| !self.is_detached(pane))
        })
    }

    pub(crate) fn takes_over_in(&self, pane: PaneId) -> Option<Held> {
        self.taking_over()
            .filter(|held| self.pane_of(*held) == Some(pane))
    }

    pub(crate) fn focused(&mut self, focused: bool) {
        for surface in &mut self.services {
            surface.focused(focused);
        }
        skip_view();
    }

    pub(crate) fn toggle_quiet(&mut self) {
        let quiet = !*self.quiet;
        self.quiet.set(quiet);
        for surface in &mut self.services {
            surface.quiet(quiet);
        }
        self.layouts.set_quiet(quiet);
        self.save_soon();
    }

    pub(crate) fn add_guest(&mut self, service: &'static str) {
        self.guests.insert(service);
        self.layouts.set_guest(service, true);
        let pane = self.focus();
        self.open_service(pane, service, Opening::Account(None));
    }

    pub(crate) fn remove_guest(&mut self, service: &'static str) {
        self.guests.remove(service);
        self.layouts.set_guest(service, false);
        self.forget_seat(service, None);
        self.save_soon();
    }

    pub(crate) fn move_seats(&mut self, shown: &[SeatId], Reordered { rows, before }: Reordered) {
        let mut seats = (*self.seats).clone();
        seats.move_rows(shown, rows, before);
        self.keep_seats(seats);
        self.save_soon();
    }

    pub(crate) fn forget_account(&mut self, service: &'static str, account: String) {
        if self.forget_seat(service, Some(account.clone())) {
            self.save_soon();
        }
        if let Some(surface) = self.surface_mut(service) {
            surface.forget(&account);
        }
    }

    fn forget_seat(&mut self, service: &str, account: Option<String>) -> bool {
        let mut seats = (*self.seats).clone();
        let seat = SeatId {
            service: service.to_owned(),
            account,
        };
        let forgotten = seats.forget(&seat);
        if forgotten {
            self.keep_seats(seats);
        }
        forgotten
    }

    fn keep_seats(&mut self, seats: SeatOrder) {
        self.layouts.set_seats(seats.clone());
        self.seats.set(seats);
    }

    pub(crate) fn closing(&mut self) {
        self.close_satellites();
        self.save_layouts();
        for surface in &mut self.services {
            surface.closing();
        }
        request_window(WindowRequest::Close);
    }
}

impl std::fmt::Debug for Social {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Social")
            .field("panes", &self.panes.len())
            .finish_non_exhaustive()
    }
}
