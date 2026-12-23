use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::time::Instant;

use rikka_clipboard::Offer;
use rikka_engine_protocol::messages::{CloseView, DragActions, to_engine};
use rikka_picture::{Feed, ImportedBuffer, Pulse, Tick};
use rikka_sync::{Mutex, MutexGuard};
use rikka_types::{CursorShape, Point, Rect, Size};

use crate::display::hub::{Command, Hub};

pub(crate) type ViewId = u32;

type Watcher = Arc<dyn Fn(Change) + Send + Sync>;
type Farewell = Box<dyn FnOnce() + Send>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    Looks,
    Popups,
}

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
pub(crate) struct Picture {
    pub(crate) feed: Feed,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) hotspot: Point,
}

#[derive(Clone, Debug)]
pub(crate) enum Cursor {
    Named(CursorShape),
    Image(Picture),
}

#[derive(Clone, Debug)]
pub(crate) struct OutgoingDrag {
    pub(crate) actions: DragActions,
    pub(crate) offer: Offer,
    pub(crate) image: Option<Picture>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Desired {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) scale: f32,
    pub(crate) reduction: f32,
    pub(crate) visible: bool,
    pub(crate) fullscreen: bool,
    pub(crate) focused: bool,
}

impl Desired {
    pub(crate) fn sized(size: Size) -> Desired {
        Desired {
            x: 0,
            y: 0,
            width: device_length(size.width, 1.0),
            height: device_length(size.height, 1.0),
            scale: 1.0,
            reduction: 1.0,
            visible: true,
            fullscreen: false,
            focused: false,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Popup {
    pub(crate) view: View,
    pub(crate) lingers: bool,
}

pub(crate) struct ViewState {
    pub(crate) id: Option<ViewId>,
    pub(crate) content: Content,
    pub(crate) desired: Desired,
    pub(crate) cursor: Cursor,
    pub(crate) caret: Option<Rect>,
    pub(crate) takes_text: bool,
    pub(crate) sensitive: bool,
    pub(crate) text_session: u32,
    pub(crate) locked: bool,
    pub(crate) drag: Option<OutgoingDrag>,
    pub(crate) accepted: DragActions,
    pub(crate) popups: Vec<Popup>,
    pub(crate) keyboard: Option<ViewId>,
}

pub(crate) struct ViewShared {
    hub: Arc<Hub>,
    pub(crate) imported: ImportedBuffer,
    pub(crate) feed: Feed,
    pulse: Pulse,
    state: Mutex<ViewState>,
    watcher: Mutex<Option<Watcher>>,
    farewell: Mutex<Option<Farewell>>,
    draws_unseen: AtomicBool,
}

impl ViewShared {
    fn new(hub: &Arc<Hub>, id: Option<ViewId>, desired: Desired) -> Arc<ViewShared> {
        let imported = ImportedBuffer::new();
        imported.keep_hidden(desired.visible);
        Arc::new_cyclic(|weak: &Weak<ViewShared>| {
            let beaten = weak.clone();
            let pulse = Pulse::new(move |tick| {
                if let Some(shared) = beaten.upgrade() {
                    shared.beat(tick);
                }
            });
            ViewShared {
                hub: Arc::clone(hub),
                imported,
                feed: Feed::new(),
                pulse,
                state: Mutex::new(ViewState {
                    id,
                    content: Content::Empty,
                    desired,
                    cursor: Cursor::Named(CursorShape::Default),
                    caret: None,
                    takes_text: false,
                    sensitive: false,
                    text_session: 0,
                    locked: false,
                    drag: None,
                    accepted: DragActions::default(),
                    popups: Vec::new(),
                    keyboard: None,
                }),
                watcher: Mutex::new(None),
                farewell: Mutex::new(None),
                draws_unseen: AtomicBool::new(false),
            }
        })
    }

    pub(crate) fn pulse(&self) -> &Pulse {
        &self.pulse
    }

    pub(crate) fn draws_unseen(&self) -> bool {
        self.draws_unseen.load(Ordering::Relaxed)
    }

    pub(crate) fn draw_unseen(&self, draws: bool) {
        self.draws_unseen.store(draws, Ordering::Relaxed);
    }

    pub(crate) fn state(&self) -> MutexGuard<'_, ViewState> {
        self.state.lock()
    }

    pub(crate) fn change(&self, change: impl FnOnce(&mut ViewState) -> bool) {
        let changed = change(&mut self.state.lock());
        if changed {
            self.wake(Change::Looks);
        }
    }

    pub(crate) fn watch(&self, watcher: impl Fn(Change) + Send + Sync + 'static) {
        *self.watcher.lock() = Some(Arc::new(watcher));
    }

    pub(crate) fn on_close(&self, closed: impl FnOnce() + Send + 'static) {
        *self.farewell.lock() = Some(Box::new(closed));
        if self.state.lock().id.is_none() {
            self.part();
        }
    }

    pub(crate) fn closed(&self) {
        self.state.lock().id = None;
        self.wake(Change::Looks);
        self.part();
    }

    fn part(&self) {
        let farewell = self.farewell.lock().take();
        if let Some(farewell) = farewell {
            farewell();
        }
    }

    pub(crate) fn wake(&self, change: Change) {
        let watcher = self.watcher.lock().clone();
        if let Some(watcher) = watcher {
            watcher(change);
        }
    }

    fn beat(&self, tick: Tick) {
        if let Some(id) = self.state.lock().id {
            self.hub.command(Command::Presented(id, tick));
        }
    }
}

impl fmt::Debug for ViewShared {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ViewShared")
            .field("id", &self.state.lock().id)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Debug)]
pub(crate) struct View(Arc<ViewShared>);

impl PartialEq for View {
    fn eq(&self, other: &View) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl View {
    pub(crate) fn unopened(hub: &Arc<Hub>, size: Size) -> View {
        View(ViewShared::new(hub, None, Desired::sized(size)))
    }

    pub(crate) fn opened(hub: &Arc<Hub>, id: ViewId, desired: Desired) -> View {
        View(ViewShared::new(hub, Some(id), desired))
    }

    pub(crate) fn opened_plainly(hub: &Arc<Hub>, id: ViewId, size: Size) -> View {
        let view = View::opened(hub, id, Desired::sized(size));
        hub.adopt(id, &view.0);
        view
    }

    pub(crate) fn of(shared: &Arc<ViewShared>) -> View {
        View(Arc::clone(shared))
    }

    pub(crate) fn shared(&self) -> &Arc<ViewShared> {
        &self.0
    }

    pub(crate) fn hub(&self) -> &Arc<Hub> {
        &self.0.hub
    }

    pub(crate) fn id(&self) -> Option<ViewId> {
        self.0.state().id
    }

    pub(crate) fn open(&self, id: ViewId) {
        let desired = {
            let mut state = self.0.state();
            state.id = Some(id);
            state.desired
        };
        self.0.hub.adopt(id, &self.0);
        self.0.hub.configure(id, None, desired);
    }

    pub(crate) fn close(&self) {
        self.send(|view| to_engine::Message::CloseView(CloseView { view }));
    }

    pub(crate) fn place(&self, bounds: Rect, scale: f32, reduction: f32) {
        self.desire(|desired| {
            desired.x = device_offset(bounds.origin.x, scale);
            desired.y = device_offset(bounds.origin.y, scale);
            desired.width = device_length(bounds.size.width, scale);
            desired.height = device_length(bounds.size.height, scale);
            desired.scale = scale;
            desired.reduction = reduction;
        });
    }

    pub(crate) fn set_visible(&self, visible: bool) {
        self.desire(|desired| desired.visible = visible);
    }

    pub(crate) fn set_fullscreen(&self, fullscreen: bool) {
        self.desire(|desired| desired.fullscreen = fullscreen);
    }

    pub(crate) fn set_focused(&self, focused: bool) {
        let popup = self.0.state().keyboard;
        match popup {
            Some(popup) => {
                self.0.state().desired.focused = focused;
                self.0.hub.focus(popup, focused);
            }
            None => self.desire(|desired| desired.focused = focused),
        }
    }

    pub(crate) fn give_keyboard(&self, popup: Option<ViewId>) {
        let (id, before, focused) = {
            let mut state = self.0.state();
            let before = std::mem::replace(&mut state.keyboard, popup);
            (state.id, before, state.desired.focused)
        };
        if before == popup || !focused {
            return;
        }
        for (view, focused) in [(before.or(id), false), (popup.or(id), true)] {
            if let Some(view) = view {
                self.0.hub.focus(view, focused);
            }
        }
    }

    pub(crate) fn keyboard(&self) -> Option<ViewId> {
        let state = self.0.state();
        state.keyboard.or(state.id)
    }

    pub(crate) fn send(&self, message: impl FnOnce(ViewId) -> to_engine::Message) {
        if let Some(id) = self.id() {
            self.0.hub.send(message(id));
        }
    }

    pub(crate) fn desire(&self, change: impl FnOnce(&mut Desired)) {
        let (id, before, after) = {
            let mut state = self.0.state();
            let before = state.desired;
            change(&mut state.desired);
            (state.id, before, state.desired)
        };
        self.0.imported.keep_hidden(after.visible);
        if let Some(id) = id {
            self.0.hub.configure(id, Some(before), after);
        }
    }
}

pub(crate) fn replace<T: PartialEq>(slot: &mut T, value: T) -> bool {
    let changed = *slot != value;
    *slot = value;
    changed
}

pub(crate) fn monotonic_nanos(at: Instant) -> u64 {
    let elapsed = Instant::now().saturating_duration_since(at);
    now_nanos().saturating_sub(u64::try_from(elapsed.as_nanos()).unwrap_or(u64::MAX))
}

pub(crate) fn now_nanos() -> u64 {
    let now = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    u64::try_from(now.tv_sec).unwrap_or(0) * 1_000_000_000 + u64::try_from(now.tv_nsec).unwrap_or(0)
}

fn device_offset(logical: f32, scale: f32) -> i32 {
    (logical * scale).round() as i32
}

fn device_length(logical: f32, scale: f32) -> u32 {
    (logical * scale).round().clamp(1.0, f32::from(u16::MAX)) as u32
}
