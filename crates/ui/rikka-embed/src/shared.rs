use std::fmt;
use std::sync::{Arc, OnceLock, Weak};

use rikka_compositor_reactor::Sender;
use rikka_picture::{Feed, ImportedBuffer, Pulse};
use rikka_sync::{Mutex, MutexGuard};
use rikka_types::{CursorShape, Point, Rect, TextTarget};
use rikka_ui::ImageSource;

use crate::embed::EmbeddedWindow;
use crate::order::{Order, Pane};

type Watcher = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone, Debug)]
pub(crate) enum Pixels {
    Imported(ImportedBuffer),
    Feed(Feed),
}

impl From<Pixels> for ImageSource {
    fn from(pixels: Pixels) -> ImageSource {
        match pixels {
            Pixels::Imported(buffer) => ImageSource::Imported(buffer),
            Pixels::Feed(feed) => ImageSource::Feed(feed),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Layer {
    pub(crate) pixels: Pixels,
    pub(crate) shown: Rect,
    pub(crate) whole: Rect,
    pub(crate) alpha: f32,
}

#[derive(Clone, Debug)]
pub(crate) enum Cursor {
    Shape(CursorShape),
    Drawn { layer: Layer, hotspot: Point },
}

#[derive(Debug)]
pub(crate) struct Looks {
    pub(crate) layers: Vec<Layer>,
    pub(crate) cursor: Cursor,
    pub(crate) text: Option<TextTarget>,
    pub(crate) locked: bool,
    pub(crate) pane: Pane,
}

pub(crate) struct Shared {
    orders: OnceLock<Sender<Order>>,
    looks: Mutex<Looks>,
    windows: Mutex<Vec<EmbeddedWindow>>,
    painter: Mutex<Option<Watcher>>,
    observer: Mutex<Option<Watcher>>,
    pulse: Pulse,
}

impl Shared {
    pub(crate) fn new(pane: Pane) -> Arc<Shared> {
        Arc::new_cyclic(|weak: &Weak<Shared>| {
            let beaten = weak.clone();
            Shared {
                orders: OnceLock::new(),
                looks: Mutex::new(Looks {
                    layers: Vec::new(),
                    cursor: Cursor::Shape(CursorShape::Default),
                    text: None,
                    locked: false,
                    pane,
                }),
                windows: Mutex::new(Vec::new()),
                painter: Mutex::new(None),
                observer: Mutex::new(None),
                pulse: Pulse::new(move |tick| {
                    if let Some(shared) = beaten.upgrade() {
                        shared.order(Order::Tick(tick));
                    }
                }),
            }
        })
    }

    pub(crate) fn opened(&self, orders: Sender<Order>) {
        if self.orders.set(orders).is_err() {
            tracing::error!("an embedded display was opened twice");
        }
    }

    pub(crate) fn order(&self, order: Order) {
        let sent = self.orders.get().is_some_and(|to| to.send(order).is_ok());
        if !sent {
            tracing::trace!("the embedded display is gone");
        }
    }

    pub(crate) fn pulse(&self) -> &Pulse {
        &self.pulse
    }

    pub(crate) fn looks(&self) -> MutexGuard<'_, Looks> {
        self.looks.lock()
    }

    pub(crate) fn place(&self, pane: Pane) {
        let moved = {
            let mut looks = self.looks.lock();
            std::mem::replace(&mut looks.pane, pane) != pane
        };
        if moved {
            self.order(Order::Place(pane));
        }
    }

    pub(crate) fn windows(&self) -> Vec<EmbeddedWindow> {
        self.windows.lock().clone()
    }

    pub(crate) fn set_windows(&self, windows: Vec<EmbeddedWindow>) {
        let changed = {
            let mut known = self.windows.lock();
            let changed = *known != windows;
            *known = windows;
            changed
        };
        if changed {
            call(&self.observer);
        }
    }

    pub(crate) fn paint_with(&self, painter: impl Fn() + Send + Sync + 'static) {
        *self.painter.lock() = Some(Arc::new(painter));
    }

    pub(crate) fn observe(&self, observer: impl Fn() + Send + Sync + 'static) {
        *self.observer.lock() = Some(Arc::new(observer));
    }

    pub(crate) fn repaint(&self) {
        call(&self.painter);
    }
}

impl fmt::Debug for Shared {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Shared")
            .field("windows", &*self.windows.lock())
            .finish_non_exhaustive()
    }
}

fn call(watcher: &Mutex<Option<Watcher>>) {
    let watcher = watcher.lock().clone();
    if let Some(watcher) = watcher {
        watcher();
    }
}
