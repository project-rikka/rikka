use std::cell::{Cell, RefCell};
use std::rc::Rc;

use futures_util::{Stream, StreamExt};
use rikka_seam::SeamClient;
use rikka_ui::{Axis, Element};
use rikka_worker::Observable;
use shell_kit::Presence;
use shell_kit::launch::Spawn;

use crate::dropdown_panel::Opening;
use crate::indicators::{Indicator, Kind, Monitor};

#[derive(Clone)]
pub(crate) struct Shelf(Rc<Inner>);

struct Inner {
    seam: SeamClient,
    all: Vec<Rc<dyn Indicator>>,
    monitor: Monitor,
    shown: RefCell<Vec<Kind>>,
    open: Cell<Option<Kind>>,
    opening: Cell<Option<Opening>>,
    presence: Presence,
    changed: Observable<()>,
}

impl Shelf {
    #[must_use]
    pub(crate) fn new(seam: SeamClient, all: Vec<Rc<dyn Indicator>>, monitor: Monitor) -> Shelf {
        Shelf(Rc::new(Inner {
            seam,
            all,
            monitor,
            shown: RefCell::new(Kind::DEFAULT.to_vec()),
            open: Cell::new(None),
            opening: Cell::new(None),
            presence: Presence::default(),
            changed: Observable::default(),
        }))
    }

    pub(crate) fn show(&self, kinds: &[String]) {
        let shown = Kind::parse_list(kinds);
        if self.0.open.get().is_some_and(|open| !shown.contains(&open)) {
            self.close();
        }
        self.0.shown.replace(shown);
        self.0.changed.set(());
    }

    #[must_use]
    pub(crate) fn shows(&self, kind: Kind) -> bool {
        self.0.shown.borrow().contains(&kind)
    }

    #[must_use]
    pub(crate) fn monitor(&self) -> &Monitor {
        &self.0.monitor
    }

    #[must_use]
    pub(crate) fn samples_vitals(&self) -> bool {
        self.shown().any(|indicator| indicator.samples_vitals())
    }

    #[must_use]
    pub(crate) fn marks(&self, axis: Axis) -> Vec<(Kind, Element)> {
        self.shown()
            .filter_map(|indicator| Some((indicator.kind(), indicator.mark(axis)?)))
            .collect()
    }

    pub(crate) fn open(&self, kind: Kind, opening: Opening) {
        let Some(indicator) = self.shown().find(|indicator| indicator.kind() == kind) else {
            return;
        };
        self.0.opening.set(Some(opening));
        self.0.open.set(Some(kind));
        self.0.presence.set(true);
        indicator.on_open();
        self.0.changed.set(());
    }

    pub(crate) fn close(&self) {
        if self.0.presence.set(false) {
            self.0.changed.set(());
        }
    }

    #[must_use]
    pub(crate) fn open_indicator(&self) -> Option<Rc<dyn Indicator>> {
        let open = self.0.open.get()?;
        self.shown().find(|indicator| indicator.kind() == open)
    }

    #[must_use]
    pub(crate) fn is_open(&self, kind: Kind) -> bool {
        self.0.presence.is_shown() && self.0.open.get() == Some(kind)
    }

    #[must_use]
    pub(crate) fn opening(&self) -> Option<Opening> {
        self.0.opening.get()
    }

    #[must_use]
    pub(crate) fn presence(&self) -> Presence {
        self.0.presence.clone()
    }

    pub(crate) fn tick(&self) {
        for indicator in self.shown() {
            indicator.tick();
        }
    }

    pub(crate) fn launch<S: Into<String>>(&self, argv: impl IntoIterator<Item = S>) {
        self.0.seam.notify(Spawn::new(argv).request());
        self.close();
    }

    pub(crate) fn changes(&self) -> impl Stream<Item = ()> + Send + 'static {
        futures_util::stream::select_all(
            self.0
                .all
                .iter()
                .map(|indicator| indicator.changes())
                .chain([
                    self.0.changed.changes().boxed(),
                    self.0.monitor.changes().boxed(),
                ]),
        )
    }

    fn shown(&self) -> impl Iterator<Item = Rc<dyn Indicator>> + '_ {
        let shown = self.0.shown.borrow().clone();
        self.0
            .all
            .iter()
            .filter(move |indicator| shown.contains(&indicator.kind()))
            .cloned()
    }
}

impl std::fmt::Debug for Shelf {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shelf")
            .field("shown", &self.0.shown.borrow())
            .field("open", &self.0.open.get())
            .finish_non_exhaustive()
    }
}
