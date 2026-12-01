use rikka_sync::{Mutex, MutexGuard};
use std::fmt;
use std::sync::{Arc, Weak};

use rikka_clipboard::Offer;
use rikka_gecko_protocol::display::{
    DeviceRect, DragAction, DragActions, EmbedderMessage, Image, TextInput, ViewId,
};
use rikka_gecko_protocol::message::ViewOpening;
use rikka_picture::{Feed, ImportedBuffer, Pulse, Tick};
use rikka_types::{CursorShape, Size};

use crate::display::hub::Hub;

pub(crate) type Watcher = Box<dyn Fn() + Send + Sync>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Content {
    #[default]
    Empty,
    Imported {
        width: u32,
        height: u32,
    },
    Feed {
        width: u32,
        height: u32,
    },
}

#[derive(Clone, Debug)]
pub(crate) enum Cursor {
    Named(CursorShape),
    Image { feed: Feed, image: Image },
}

impl Default for Cursor {
    fn default() -> Cursor {
        Cursor::Named(CursorShape::Default)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct DragIcon {
    pub(crate) feed: Feed,
    pub(crate) image: Image,
}

#[derive(Clone, Debug)]
pub(crate) struct OutgoingDrag {
    pub(crate) serial: u32,
    pub(crate) actions: DragActions,
    pub(crate) offer: Option<Offer>,
    pub(crate) icon: Option<DragIcon>,
    pub(crate) entered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Desired {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) scale: f64,
    pub(crate) visible: bool,
    pub(crate) focused: bool,
}

#[derive(Debug)]
pub(crate) struct ViewState {
    pub(crate) content: Content,
    pub(crate) desired: Desired,
    pub(crate) attached: bool,
    pub(crate) want_frames: bool,
    pub(crate) cursor: Cursor,
    pub(crate) caret: Option<DeviceRect>,
    pub(crate) text_input: Option<TextInput>,
    pub(crate) locked: bool,
    pub(crate) drag: Option<OutgoingDrag>,
    pub(crate) drop_action: DragAction,
}

pub(crate) struct ViewShared {
    id: ViewId,
    hub: Arc<Hub>,
    pub(crate) imported: ImportedBuffer,
    pub(crate) feed: Feed,
    pulse: Pulse,
    state: Mutex<ViewState>,
    watcher: Mutex<Option<Watcher>>,
}

impl ViewShared {
    pub(crate) fn new(hub: &Arc<Hub>, id: ViewId, desired: Desired) -> Arc<ViewShared> {
        Arc::new_cyclic(|weak: &Weak<ViewShared>| {
            let beaten = weak.clone();
            let pulse = Pulse::new(move |tick| {
                if let Some(shared) = beaten.upgrade() {
                    shared.beat(tick);
                }
            });
            ViewShared {
                id,
                hub: Arc::clone(hub),
                imported: ImportedBuffer::new(),
                feed: Feed::new(),
                pulse,
                state: Mutex::new(ViewState {
                    content: Content::Empty,
                    desired,
                    attached: false,
                    want_frames: false,
                    cursor: Cursor::default(),
                    caret: None,
                    text_input: None,
                    locked: false,
                    drag: None,
                    drop_action: DragAction::Declined,
                }),
                watcher: Mutex::new(None),
            }
        })
    }

    pub(crate) fn id(&self) -> ViewId {
        self.id
    }

    pub(crate) fn hub(&self) -> &Arc<Hub> {
        &self.hub
    }

    pub(crate) fn pulse(&self) -> &Pulse {
        &self.pulse
    }

    pub(crate) fn state(&self) -> MutexGuard<'_, ViewState> {
        self.state.lock()
    }

    pub(crate) fn change(&self, change: impl FnOnce(&mut ViewState) -> bool) {
        let changed = change(&mut self.state.lock());
        if changed {
            self.wake();
        }
    }

    pub(crate) fn watch(&self, watcher: Watcher) {
        *self.watcher.lock() = Some(watcher);
    }

    pub(crate) fn wake(&self) {
        if let Some(watcher) = self.watcher.lock().as_ref() {
            watcher();
        }
    }

    fn beat(&self, tick: Tick) {
        if !self.state.lock().want_frames {
            return;
        }
        self.hub.send(EmbedderMessage::Frame {
            view: self.id,
            time: monotonic_nanos(tick.at),
            period: u64::try_from(tick.period.as_nanos()).unwrap_or(u64::MAX),
        });
        self.wake();
    }
}

impl Drop for ViewShared {
    fn drop(&mut self) {
        self.hub.forget(self.id);
    }
}

impl fmt::Debug for ViewShared {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ViewShared")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

pub(crate) fn replace<T: PartialEq>(slot: &mut T, value: T) -> bool {
    let changed = *slot != value;
    *slot = value;
    changed
}

fn monotonic_nanos(at: std::time::Instant) -> u64 {
    let now = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    let now_nanos = u64::try_from(now.tv_sec).unwrap_or(0) * 1_000_000_000
        + u64::try_from(now.tv_nsec).unwrap_or(0);
    let elapsed = std::time::Instant::now().saturating_duration_since(at);
    now_nanos.saturating_sub(u64::try_from(elapsed.as_nanos()).unwrap_or(u64::MAX))
}

#[derive(Clone, Debug)]
pub(crate) struct View(Arc<ViewShared>);

impl View {
    pub(crate) fn new(shared: Arc<ViewShared>) -> View {
        View(shared)
    }

    pub(crate) fn id(&self) -> ViewId {
        self.0.id
    }

    pub(crate) fn shared(&self) -> &Arc<ViewShared> {
        &self.0
    }

    pub(crate) fn opening(&self) -> ViewOpening {
        let desired = self.0.state.lock().desired;
        ViewOpening {
            id: self.0.id,
            width: desired.width,
            height: desired.height,
            scale: desired.scale,
        }
    }

    pub(crate) fn resize(&self, size: Size, scale: f64) {
        let width = device_length(size.width, scale);
        let height = device_length(size.height, scale);
        self.desire(|desired| {
            desired.width = width;
            desired.height = height;
            desired.scale = scale;
        });
    }

    pub(crate) fn set_visible(&self, visible: bool) {
        self.desire(|desired| desired.visible = visible);
    }

    pub(crate) fn set_focused(&self, focused: bool) {
        self.desire(|desired| desired.focused = focused);
    }

    pub(crate) fn set_fullscreen(&self, fullscreen: bool) {
        self.send(EmbedderMessage::Fullscreen {
            view: self.0.id,
            fullscreen,
        });
    }

    pub(crate) fn send(&self, message: EmbedderMessage) {
        self.0.hub.send(message);
    }

    fn desire(&self, change: impl FnOnce(&mut Desired)) {
        let (before, after, attached) = {
            let mut state = self.0.state.lock();
            let before = state.desired;
            change(&mut state.desired);
            (before, state.desired, state.attached)
        };
        if attached {
            self.0.hub.send_changes(self.0.id, Some(before), after);
        }
    }
}

pub(crate) fn device_length(logical: f32, scale: f64) -> u32 {
    (f64::from(logical) * scale)
        .round()
        .clamp(1.0, f64::from(u16::MAX)) as u32
}
