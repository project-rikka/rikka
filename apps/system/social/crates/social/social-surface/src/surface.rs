use futures_util::future::BoxFuture;
use rikka_types::Size;
use rikka_ui::{Element, State};
use social_kit::{
    Address, Alert, Found, Opening, Presence, Saved, Service, ShareTarget, SharedLink, Thread,
    ViewId,
};
use social_playback::{NowPlaying, Order};

pub type Searching = BoxFuture<'static, Vec<Found>>;
pub type Keeping = BoxFuture<'static, Vec<Saved>>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Room {
    Shown(Size),
    Hidden,
}

pub trait Surface: State {
    fn service(&self) -> &'static Service;

    fn start(&mut self);

    fn presences(&self) -> Vec<Presence>;

    fn open(&mut self, view: ViewId, opening: Opening);

    fn close(&mut self, view: ViewId);

    fn arrange(&mut self, view: ViewId, room: Room);

    fn view(&self, view: ViewId) -> Element;

    fn title(&self, view: ViewId) -> String;

    fn address(&self, view: ViewId) -> Option<Address>;

    fn account(&self, view: ViewId) -> Option<String>;

    fn keepable(&self, view: ViewId) -> Option<Saved>;

    fn can_go_back(&self, view: ViewId) -> bool;

    fn back(&mut self, view: ViewId);

    fn claims(&self, url: &str) -> bool;

    fn inbox(&self) -> Vec<Thread> {
        Vec::new()
    }

    fn unread_threads(&self) -> u32 {
        self.inbox()
            .iter()
            .filter(|thread| thread.unread > 0 && !thread.muted)
            .count() as u32
    }

    fn alerts(&self) -> Vec<Alert> {
        Vec::new()
    }

    fn unlisted_alerts(&self) -> u32 {
        0
    }

    fn see_alerts(&mut self) {}

    fn alert_opened(&mut self, alert: &Alert) {
        let _ = alert;
    }

    fn find(&self, query: &str) -> Vec<Found>;

    fn translates(&self) -> bool {
        false
    }

    fn search(&self, query: &str) -> Vec<Searching> {
        let _ = query;
        Vec::new()
    }

    fn share_targets(&self) -> Vec<ShareTarget> {
        Vec::new()
    }

    fn share(&mut self, target: &ShareTarget, shared: &SharedLink) -> Option<Opening> {
        let _ = (target, shared);
        None
    }

    fn keep(&mut self, address: &Address, kept: bool) {
        let _ = (address, kept);
    }

    fn kept(&self) -> Vec<Keeping> {
        Vec::new()
    }

    fn now(&self) -> Option<Element> {
        None
    }

    /// What the desktop's media controls show for this service; every change is told through
    /// `Opener::playback_changed`.
    fn now_playing(&self) -> NowPlaying {
        NowPlaying::Nothing
    }

    /// Carries out an order of the desktop's media controls, outside every view's scope.
    fn steer(&mut self, order: Order) {
        let _ = order;
    }

    fn forget(&mut self, account: &str);

    fn quiet(&mut self, quiet: bool) {
        let _ = quiet;
    }

    fn focused(&mut self, focused: bool) {
        let _ = focused;
    }

    fn closing(&mut self) {}

    fn takes_over(&self) -> Option<ViewId> {
        None
    }

    fn windowed(&mut self) {}
}
