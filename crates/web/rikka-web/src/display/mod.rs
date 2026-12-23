mod drag;
mod hub;
pub(crate) mod input;
mod selection;
mod surface;
mod view;

use std::collections::HashMap;
use std::io;
use std::os::fd::OwnedFd;
use std::sync::{Arc, Weak};
use std::thread::JoinHandle;
use std::time::Instant;

use rikka_clipboard::Clipboard;
use rikka_engine_protocol::messages::text_input_changed::Type as TextType;
use rikka_engine_protocol::messages::view_opened::Kind;
use rikka_engine_protocol::messages::{
    CursorChanged, DragStarted, FromEngine, Rect as WireRect, Screen, Screens, ToEngine,
    ViewOpened, ViewRequested, cursor_changed, from_engine, to_engine,
};
use rikka_engine_protocol::{Inbox, Packet, Queue, Receipt};
use rikka_picture::Feed;
use rikka_types::{CursorShape, Point, Rect, Size};
use rikka_worker::{CommandReceiver, command_channel, saturating_timespec};
use rustix::event::{PollFd, PollFlags, poll};
use rustix::io::Errno;

pub(crate) use drag::{Hover, IncomingDrag};
pub(crate) use hub::Hub;
pub(crate) use view::{
    Change, Content, Cursor, OutgoingDrag, Picture, Popup, View, ViewId, ViewShared, now_nanos,
};

use hub::Command;
use selection::Selections;
use surface::{Surface, SurfaceError, read_bitmap};
use view::replace;
pub(crate) use view::{Desired, ViewState};

const LEAST_SCREEN: (u32, u32) = (1920, 1080);

type Notify = Box<dyn Fn(Notice) + Send>;

#[derive(Debug)]
pub(crate) enum Notice {
    Message(from_engine::Message),
    Fullscreen(ViewId, bool),
    FocusWanted(ViewId),
    Floating(View, Size),
    Disconnected,
}

pub(crate) struct Display {
    hub: Arc<Hub>,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for Display {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Display").finish_non_exhaustive()
    }
}

impl Display {
    pub(crate) fn start(
        socket: OwnedFd,
        clipboard: Option<Clipboard>,
        notify: impl Fn(Notice) + Send + 'static,
    ) -> io::Result<Display> {
        let (commands, received) = command_channel(|| Command::Stop)?;
        let hub = Arc::new(Hub::new(commands));
        hub.send(to_engine::Message::Start(
            rikka_engine_protocol::messages::Start {
                screens: vec![screen(Size::ZERO, 1.0)],
            },
        ));
        let reactor = Reactor {
            hub: Arc::clone(&hub),
            commands: received,
            socket,
            inbox: Inbox::default(),
            outgoing: Queue::default(),
            views: HashMap::new(),
            popups: HashMap::new(),
            unclaimed: HashMap::new(),
            surfaces: HashMap::new(),
            generation: 0,
            selections: Selections::start(clipboard, &hub),
            notify: Box::new(notify),
        };
        let thread = std::thread::Builder::new()
            .name("rikka-web-engine".into())
            .spawn(move || reactor.run())?;
        Ok(Display {
            hub,
            thread: Some(thread),
        })
    }

    pub(crate) fn stop(&self) {
        self.hub.command(Command::Stop);
    }

    pub(crate) fn hub(&self) -> &Arc<Hub> {
        &self.hub
    }

    pub(crate) fn view(&self, size: Size) -> View {
        View::unopened(&self.hub, size)
    }
}

impl Drop for Display {
    fn drop(&mut self) {
        self.stop();
        if let Some(thread) = self.thread.take() {
            crate::threads::join(thread);
        }
    }
}

pub(crate) fn screen(window: Size, scale: f32) -> Screen {
    let width = (window.width * scale).round() as u32;
    let height = (window.height * scale).round() as u32;
    let least = |length: u32| (length as f32 * scale).round() as u32;
    let bounds = WireRect {
        x: 0,
        y: 0,
        width: width.max(least(LEAST_SCREEN.0)),
        height: height.max(least(LEAST_SCREEN.1)),
    };
    let work_area = match window.is_empty() {
        true => bounds,
        false => WireRect {
            width,
            height,
            ..bounds
        },
    };
    Screen {
        bounds: Some(bounds),
        work_area: Some(work_area),
        scale,
        refresh_rate: 60.0,
    }
}

pub(crate) fn screens(screen: Screen) -> to_engine::Message {
    to_engine::Message::Screens(Screens {
        screens: vec![screen],
    })
}

#[derive(Clone, Copy)]
enum Source {
    Wake,
    Socket,
    Surface(ViewId),
    Fence(ViewId),
}

enum Flow {
    Continue,
    Stop,
}

struct Unclaimed {
    bounds: Rect,
    stands_alone: bool,
}

struct ShownPopup {
    view: View,
    root: Weak<ViewShared>,
}

struct Reactor {
    hub: Arc<Hub>,
    commands: CommandReceiver<Command>,
    socket: OwnedFd,
    inbox: Inbox,
    outgoing: Queue<ToEngine>,
    views: HashMap<ViewId, Weak<ViewShared>>,
    popups: HashMap<ViewId, ShownPopup>,
    unclaimed: HashMap<ViewId, Unclaimed>,
    surfaces: HashMap<ViewId, Surface>,
    generation: u64,
    selections: Selections,
    notify: Notify,
}

impl Reactor {
    fn run(mut self) {
        loop {
            let ready = match self.wait() {
                Ok(ready) => ready,
                Err(error) => {
                    tracing::error!(%error, "engine connection failed to wait");
                    break;
                }
            };
            if let Flow::Stop = self.dispatch(ready) {
                break;
            }
            self.pass_unseen_frames();
        }
        (self.notify)(Notice::Disconnected);
    }

    fn pass_unseen_frames(&mut self) {
        let now = Instant::now();
        let due: Vec<ViewId> = self
            .surfaces
            .iter()
            .filter(|(_, surface)| surface.unseen_at().is_some_and(|at| at <= now))
            .map(|(view, _)| *view)
            .collect();
        for view in due {
            self.serve_surface(view, |surface, _| surface.pass_unseen());
        }
    }

    fn wait(&self) -> io::Result<Vec<(Source, PollFlags)>> {
        let mut sources = vec![Source::Wake, Source::Socket];
        let mut fds = vec![
            PollFd::new(&self.commands, PollFlags::IN),
            PollFd::new(
                &self.socket,
                writable(PollFlags::IN, !self.outgoing.is_empty()),
            ),
        ];
        for (view, surface) in &self.surfaces {
            sources.push(Source::Surface(*view));
            fds.push(PollFd::from_borrowed_fd(
                surface.socket(),
                writable(PollFlags::IN, surface.wants_write()),
            ));
            if let Some(fence) = surface.fence() {
                sources.push(Source::Fence(*view));
                fds.push(PollFd::from_borrowed_fd(fence, PollFlags::IN));
            }
        }
        let unseen = self.surfaces.values().filter_map(Surface::unseen_at).min();
        loop {
            let timeout =
                unseen.map(|at| saturating_timespec(at.saturating_duration_since(Instant::now())));
            match poll(&mut fds, timeout.as_ref()) {
                Ok(_) => break,
                Err(Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(sources
            .into_iter()
            .zip(fds.iter().map(PollFd::revents))
            .filter(|(_, revents)| !revents.is_empty())
            .collect())
    }

    fn dispatch(&mut self, ready: Vec<(Source, PollFlags)>) -> Flow {
        for (source, revents) in ready {
            let flow = match source {
                Source::Wake => self.drain_commands(),
                Source::Socket => self.serve_socket(revents),
                Source::Surface(view) => {
                    let readable =
                        revents.intersects(PollFlags::IN | PollFlags::HUP | PollFlags::ERR);
                    self.serve_surface(view, |surface, inbox| match readable {
                        true => surface.receive(inbox),
                        false => surface.flush(),
                    });
                    Flow::Continue
                }
                Source::Fence(view) => {
                    self.serve_surface(view, |surface, _| surface.advance());
                    Flow::Continue
                }
            };
            if let Flow::Stop = flow {
                return Flow::Stop;
            }
        }
        if let Err(error) = self.outgoing.flush(&self.socket) {
            tracing::info!(%error, "engine connection closed");
            return Flow::Stop;
        }
        Flow::Continue
    }

    fn drain_commands(&mut self) -> Flow {
        let commands: Vec<Command> = self.commands.drain().collect();
        for command in commands {
            match command {
                Command::Send(packet) => {
                    if let Err(error) = self.outgoing.push(packet) {
                        tracing::error!(%error, "failed to pack a message to the engine");
                    }
                }
                Command::Adopt(view, shared) => {
                    self.unclaimed.remove(&view);
                    self.serve_surface(view, |surface, _| surface.claim(shared.clone()));
                    self.views.insert(view, shared);
                }
                Command::Released {
                    view,
                    generation,
                    frame,
                } => self.serve_surface(view, |surface, _| {
                    match surface.generation() == generation {
                        true => surface.released(frame),
                        false => Ok(()),
                    }
                }),
                Command::Presented(view, tick) => {
                    self.serve_surface(view, |surface, _| surface.presented(tick));
                }
                Command::Hidden(view) => {
                    self.serve_surface(view, |surface, _| surface.hidden());
                }
                Command::Stop => return Flow::Stop,
            }
        }
        Flow::Continue
    }

    fn serve_socket(&mut self, revents: PollFlags) -> Flow {
        if !revents.intersects(PollFlags::IN | PollFlags::HUP | PollFlags::ERR) {
            return Flow::Continue;
        }
        loop {
            match self.inbox.receive::<FromEngine>(&self.socket) {
                Ok(Receipt::Packet(packet)) => self.handle(packet),
                Ok(Receipt::Drained) => return Flow::Continue,
                Ok(Receipt::Closed) => return Flow::Stop,
                Err(error) => {
                    tracing::error!(%error, "engine connection failed");
                    return Flow::Stop;
                }
            }
        }
    }

    fn serve_surface(
        &mut self,
        view: ViewId,
        serve: impl FnOnce(&mut Surface, &mut Inbox) -> Result<(), SurfaceError>,
    ) {
        let Some(surface) = self.surfaces.get_mut(&view) else {
            return;
        };
        if let Err(error) = serve(surface, &mut self.inbox) {
            tracing::debug!(%error, view, "engine surface ended");
            self.surfaces.remove(&view);
        }
    }

    fn shared(&self, view: ViewId) -> Option<Arc<ViewShared>> {
        match self.popups.get(&view) {
            Some(popup) => Some(Arc::clone(popup.view.shared())),
            None => self.views.get(&view)?.upgrade(),
        }
    }

    fn change(&self, view: ViewId, change: impl FnOnce(&mut ViewState) -> bool) {
        if let Some(shared) = self.shared(view) {
            shared.change(change);
        }
    }

    fn handle(&mut self, mut packet: Packet<FromEngine>) {
        let Some(message) = packet.message.message.take() else {
            return;
        };
        match message {
            from_engine::Message::ViewOpened(opened) => self.open_view(&opened),
            from_engine::Message::ViewClosed(closed) => self.close_view(closed.view),
            from_engine::Message::ViewRequested(requested) => self.serve_view_request(&requested),
            from_engine::Message::SurfaceOpened(opened) => {
                if let Some(socket) = packet.take(opened.fd) {
                    self.attach_surface(opened.view, socket);
                }
            }
            from_engine::Message::CursorChanged(changed) => {
                self.change_cursor(changed, &mut packet)
            }
            from_engine::Message::PointerLockChanged(changed) => {
                self.change(changed.view, |state| {
                    replace(&mut state.locked, changed.locked)
                });
            }
            from_engine::Message::TextInputChanged(changed) => {
                let takes_text = !matches!(
                    changed.r#type(),
                    TextType::Unspecified | TextType::None | TextType::Password
                );
                self.change(changed.view, |state| {
                    state.takes_text = takes_text;
                    state.sensitive = changed.sensitive;
                    state.text_session = state.text_session.wrapping_add(1);
                    true
                });
            }
            from_engine::Message::CaretMoved(moved) => {
                let caret = moved.bounds.map(|bounds| {
                    Rect::new(
                        bounds.x as f32,
                        bounds.y as f32,
                        bounds.width as f32,
                        bounds.height as f32,
                    )
                });
                self.change(moved.view, |state| replace(&mut state.caret, caret));
            }
            from_engine::Message::SelectionPublished(published) => {
                let offer = drag::read_offer(published.data, &packet);
                self.selections.publish(published.primary, offer);
            }
            from_engine::Message::SelectionWanted(wanted) => {
                self.selections
                    .read(&self.hub, wanted.request, wanted.primary, wanted.mime_type);
            }
            from_engine::Message::DragStarted(started) => self.start_drag(started, &mut packet),
            from_engine::Message::DragAccepted(accepted) => {
                let action = accepted.action.unwrap_or_default();
                self.change(accepted.view, |state| replace(&mut state.accepted, action));
            }
            message => (self.notify)(Notice::Message(message)),
        }
    }

    fn root(&self, view: ViewId) -> Option<Arc<ViewShared>> {
        match self.popups.get(&view) {
            Some(popup) => popup.root.upgrade(),
            None => self.views.get(&view)?.upgrade(),
        }
    }

    fn open_view(&mut self, opened: &ViewOpened) {
        let bounds = opened.bounds.map(rect).unwrap_or(Rect::ZERO);
        let Some(root) = self.root(opened.parent) else {
            self.unclaimed.insert(
                opened.view,
                Unclaimed {
                    bounds,
                    stands_alone: opened.kind() == Kind::Window,
                },
            );
            return;
        };
        let Desired {
            scale, reduction, ..
        } = root.state().desired;
        let wanted = Desired {
            reduction,
            ..desired(bounds, scale)
        };
        let view = View::opened(&self.hub, opened.view, wanted);
        let shared = Arc::downgrade(view.shared());
        self.serve_surface(opened.view, |surface, _| surface.claim(shared));
        self.popups.insert(
            opened.view,
            ShownPopup {
                view: view.clone(),
                root: Arc::downgrade(&root),
            },
        );
        root.state().popups.push(Popup {
            view,
            lingers: opened.kind() == Kind::Tooltip,
        });
    }

    fn close_view(&mut self, view: ViewId) {
        self.surfaces.remove(&view);
        let adopted = self.views.remove(&view);
        self.unclaimed.remove(&view);
        let Some(popup) = self.popups.remove(&view) else {
            if let Some(shared) = adopted.and_then(|shared| shared.upgrade()) {
                shared.closed();
            }
            return;
        };
        let Some(root) = popup.root.upgrade() else {
            return;
        };
        let held_keyboard = {
            let mut state = root.state();
            state.popups.retain(|other| other.view != popup.view);
            state.keyboard == Some(view)
        };
        if held_keyboard {
            root.state().keyboard = None;
            let (id, focused) = {
                let state = root.state();
                (state.id, state.desired.focused)
            };
            if let Some(id) = id.filter(|_| focused) {
                self.hub.focus(id, true);
            }
        }
        root.wake(Change::Popups);
    }

    fn serve_view_request(&mut self, requested: &ViewRequested) {
        let view = requested.view;
        if let Some(unclaimed) = self.unclaimed.get_mut(&view) {
            if let Some(wanted) = requested.bounds {
                unclaimed.bounds = rect(wanted);
            }
            if requested.visible == Some(true) && unclaimed.stands_alone {
                let bounds = unclaimed.bounds;
                self.unclaimed.remove(&view);
                let floating = View::opened(&self.hub, view, desired(bounds, 1.0));
                let shared = Arc::downgrade(floating.shared());
                self.serve_surface(view, |surface, _| surface.claim(shared.clone()));
                self.views.insert(view, shared);
                (self.notify)(Notice::Floating(floating, bounds.size));
            }
            return;
        }
        if let Some(popup) = self.popups.get(&view) {
            popup.view.desire(|desired| {
                if let Some(wanted) = requested.bounds {
                    desired.x = wanted.x;
                    desired.y = wanted.y;
                    desired.width = wanted.width.max(1);
                    desired.height = wanted.height.max(1);
                }
                if let Some(visible) = requested.visible {
                    desired.visible = visible;
                }
            });
            let Some(root) = popup.root.upgrade() else {
                return;
            };
            if requested.focused == Some(true) {
                View::of(&root).give_keyboard(Some(view));
            }
            root.wake(Change::Popups);
            return;
        }
        if let Some(fullscreen) = requested.fullscreen {
            (self.notify)(Notice::Fullscreen(view, fullscreen));
        }
        if requested.focused == Some(true) {
            (self.notify)(Notice::FocusWanted(view));
        }
    }

    fn change_cursor(&self, changed: CursorChanged, packet: &mut Packet<FromEngine>) {
        let cursor = match changed.cursor {
            Some(cursor_changed::Cursor::Name(name)) => Cursor::Named(match name.as_str() {
                "none" => CursorShape::Hidden,
                name => CursorShape::from_css(name).unwrap_or_default(),
            }),
            Some(cursor_changed::Cursor::Image(image)) => {
                let hotspot = image.hotspot.unwrap_or_default();
                match picture(image.bitmap, Point::new(hotspot.x, hotspot.y), packet) {
                    Some(picture) => Cursor::Image(picture),
                    None => return,
                }
            }
            None => return,
        };
        self.change(changed.view, |state| {
            state.cursor = cursor;
            true
        });
    }

    fn start_drag(&self, started: DragStarted, packet: &mut Packet<FromEngine>) {
        let offer = drag::read_offer(started.data, packet);
        let offset = started.image_offset.unwrap_or_default();
        let image = picture(started.image, Point::new(offset.x, offset.y), packet);
        let actions = started.actions.unwrap_or_default();
        self.change(started.view, |state| {
            state.drag = Some(OutgoingDrag {
                actions,
                offer,
                image,
            });
            true
        });
    }

    fn attach_surface(&mut self, view: ViewId, socket: OwnedFd) {
        if let Err(error) = rustix::io::ioctl_fionbio(&socket, true) {
            tracing::warn!(%error, view, "failed to configure an engine surface");
            return;
        }
        let shared = self.shared(view).map(|shared| Arc::downgrade(&shared));
        self.generation += 1;
        self.surfaces.insert(
            view,
            Surface::new(view, shared, Arc::clone(&self.hub), socket, self.generation),
        );
    }
}

fn rect(bounds: WireRect) -> Rect {
    Rect::new(
        bounds.x as f32,
        bounds.y as f32,
        bounds.width as f32,
        bounds.height as f32,
    )
}

fn desired(bounds: Rect, scale: f32) -> Desired {
    Desired {
        x: bounds.origin.x as i32,
        y: bounds.origin.y as i32,
        width: (bounds.size.width as u32).max(1),
        height: (bounds.size.height as u32).max(1),
        scale,
        reduction: 1.0,
        visible: false,
        fullscreen: false,
        focused: false,
    }
}

fn picture(
    bitmap: Option<rikka_engine_protocol::messages::Bitmap>,
    hotspot: Point,
    packet: &mut Packet<FromEngine>,
) -> Option<Picture> {
    let bitmap = bitmap?;
    match read_bitmap(&bitmap, packet.take(bitmap.fd)) {
        Ok(rgba) => {
            let feed = Feed::new();
            feed.show(bitmap.width, bitmap.height, rgba);
            Some(Picture {
                feed,
                width: bitmap.width,
                height: bitmap.height,
                hotspot,
            })
        }
        Err(error) => {
            tracing::debug!(%error, "failed to read an engine image");
            None
        }
    }
}

fn writable(flags: PollFlags, pending: bool) -> PollFlags {
    match pending {
        true => flags | PollFlags::OUT,
        false => flags,
    }
}
