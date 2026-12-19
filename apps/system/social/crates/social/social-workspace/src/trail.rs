use social_kit::ViewId;

pub const MOST_STOPS: usize = 16;
pub const MOST_RESTING: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Held {
    pub service: &'static str,
    pub view: ViewId,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Pick {
    pub service: &'static str,
    pub account: String,
    pub id: String,
    pub view: ViewId,
}

impl Pick {
    #[must_use]
    pub fn held(&self) -> Held {
        Held {
            service: self.service,
            view: self.view,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Shown {
    Start,
    Service { service: &'static str, view: ViewId },
    Inbox(Option<Pick>),
    Alerts,
    Saved,
    Settings,
}

impl Shown {
    #[must_use]
    pub fn held(&self) -> Option<Held> {
        match self {
            Shown::Service { service, view } => Some(Held {
                service,
                view: *view,
            }),
            Shown::Inbox(Some(pick)) => Some(pick.held()),
            Shown::Start | Shown::Inbox(None) | Shown::Alerts | Shown::Saved | Shown::Settings => {
                None
            }
        }
    }

    #[must_use]
    pub fn is_place_of(&self, other: &Shown) -> bool {
        matches!((self, other), (Shown::Inbox(_), Shown::Inbox(_))) || self == other
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trail {
    stops: Vec<Shown>,
    resting: Vec<Held>,
}

impl Trail {
    #[must_use]
    pub fn new(shown: Shown) -> Trail {
        Trail {
            stops: vec![shown],
            resting: Vec::new(),
        }
    }

    #[must_use]
    pub fn shown(&self) -> &Shown {
        self.stops.last().unwrap_or(&Shown::Start)
    }

    #[must_use]
    pub fn can_go_back(&self) -> bool {
        self.stops.len() > 1
    }

    pub fn held(&self) -> impl Iterator<Item = Held> + '_ {
        self.stops
            .iter()
            .filter_map(Shown::held)
            .chain(self.resting.iter().copied())
    }

    pub fn find(&self, service: &str, mut fits: impl FnMut(ViewId) -> bool) -> Option<ViewId> {
        self.stops
            .iter()
            .rev()
            .filter(|stop| matches!(stop, Shown::Service { .. }))
            .filter_map(Shown::held)
            .chain(self.resting.iter().rev().copied())
            .find(|held| held.service == service && fits(held.view))
            .map(|held| held.view)
    }

    pub fn show(&mut self, shown: Shown) -> Option<Vec<Held>> {
        if self.shown().is_place_of(&shown) {
            return None;
        }
        let raised = match self.stops.iter().position(|stop| stop.is_place_of(&shown)) {
            Some(at) => self.stops.remove(at),
            None => {
                if let Some(raised) = shown.held() {
                    self.resting.retain(|held| *held != raised);
                }
                shown
            }
        };
        self.stops.push(raised);
        let excess = self.stops.len().saturating_sub(MOST_STOPS);
        let evicted: Vec<Shown> = self.stops.drain(..excess).collect();
        let mut closed = Vec::new();
        for stop in evicted {
            self.release(stop, &mut closed);
        }
        Some(closed)
    }

    pub fn back(&mut self) -> Option<Vec<Held>> {
        if !self.can_go_back() {
            return None;
        }
        let mut closed = Vec::new();
        if let Some(left) = self.stops.pop() {
            self.release(left, &mut closed);
        }
        Some(closed)
    }

    pub fn pick(&mut self, pick: Pick) -> Option<Held> {
        let Some(Shown::Inbox(chosen)) = self.stops.last_mut() else {
            return Some(pick.held());
        };
        chosen.replace(pick).as_ref().map(Pick::held)
    }

    fn release(&mut self, stop: Shown, closed: &mut Vec<Held>) {
        match stop {
            Shown::Service { service, view } => {
                self.resting.push(Held { service, view });
                let excess = self.resting.len().saturating_sub(MOST_RESTING);
                closed.extend(self.resting.drain(..excess));
            }
            Shown::Inbox(Some(pick)) => closed.push(pick.held()),
            Shown::Start | Shown::Inbox(None) | Shown::Alerts | Shown::Saved | Shown::Settings => {}
        }
    }
}
