mod drag;
mod hub;
mod selection;
mod socket;
mod surface;
mod view;

use std::collections::HashMap;
use std::io;
use std::os::fd::{AsFd, OwnedFd};
use std::sync::{Arc, Weak};
use std::thread::JoinHandle;

use rikka_clipboard::Clipboard;
use rikka_gecko_protocol::display::{EmbedderMessage, GeckoMessage, ViewId};
use rikka_gecko_protocol::packet::Message;
use rikka_picture::{Feed, SharedGpu};
use rikka_types::{CursorShape, Size};
use rikka_worker::{CommandReceiver, command_channel};
use rustix::event::{PollFd, PollFlags, poll};
use rustix::io::Errno;

pub(crate) use socket::pair;
pub(crate) use view::{Content, Cursor, View, ViewShared};

use hub::{Command, Hub};
use selection::Selections;
use socket::{Inbox, Queue, Receipt};
use surface::{Surface, read_image};
use view::{Desired, ViewState, device_length, replace};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DisplayEvent {
    FullscreenRequested { view: ViewId, fullscreen: bool },
    FocusRequested { view: ViewId },
}

type Notify = Box<dyn Fn(DisplayEvent) + Send>;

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
        notify: impl Fn(DisplayEvent) + Send + 'static,
    ) -> io::Result<Display> {
        let (commands, received) = command_channel(|| Command::Stop)?;
        let hub = Arc::new(Hub::new(commands));
        let reactor = Reactor {
            hub: Arc::clone(&hub),
            commands: received,
            socket,
            inbox: Inbox::new(),
            outgoing: Queue::default(),
            views: HashMap::new(),
            surfaces: HashMap::new(),
            generation: 0,
            gpu: None,
            selections: Selections::start(clipboard, &hub),
            notify: Box::new(notify),
        };
        let thread = std::thread::Builder::new()
            .name("rikka-web-display".into())
            .spawn(move || reactor.run())?;
        Ok(Display {
            hub,
            thread: Some(thread),
        })
    }

    pub(crate) fn set_gpu(&self, gpu: Option<SharedGpu>) {
        self.hub.command(Command::Gpu(gpu));
    }

    pub(crate) fn view(&self, size: Size, scale: f64) -> View {
        let id = self.hub.next_view();
        let shared = ViewShared::new(
            &self.hub,
            id,
            Desired {
                width: device_length(size.width, scale),
                height: device_length(size.height, scale),
                scale,
                visible: true,
                focused: false,
            },
        );
        self.hub.command(Command::Adopt(Arc::downgrade(&shared)));
        View::new(shared)
    }
}

impl Drop for Display {
    fn drop(&mut self) {
        self.hub.command(Command::Stop);
        if let Some(thread) = self.thread.take() {
            crate::threads::join(thread);
        }
    }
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

struct Reactor {
    hub: Arc<Hub>,
    commands: CommandReceiver<Command>,
    socket: OwnedFd,
    inbox: Inbox,
    outgoing: Queue<EmbedderMessage>,
    views: HashMap<ViewId, Weak<ViewShared>>,
    surfaces: HashMap<ViewId, Surface>,
    generation: u64,
    gpu: Option<SharedGpu>,
    selections: Selections,
    notify: Notify,
}

impl Reactor {
    fn run(mut self) {
        loop {
            let ready = match self.wait() {
                Ok(ready) => ready,
                Err(error) => {
                    tracing::error!(%error, "engine display failed to wait");
                    break;
                }
            };
            if let Flow::Stop = self.dispatch(ready) {
                break;
            }
        }
        self.selections.withdraw_all();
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
        loop {
            match poll(&mut fds, None) {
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
                    self.serve_surface(view, revents);
                    Flow::Continue
                }
                Source::Fence(view) => {
                    self.advance_surface(view);
                    Flow::Continue
                }
            };
            if let Flow::Stop = flow {
                return Flow::Stop;
            }
        }
        if let Err(error) = self.outgoing.flush(self.socket.as_fd()) {
            tracing::info!(%error, "engine display channel closed");
            return Flow::Stop;
        }
        Flow::Continue
    }

    fn drain_commands(&mut self) -> Flow {
        let commands: Vec<Command> = self.commands.drain().collect();
        for command in commands {
            match command {
                Command::Send(message) => self.outgoing.push(message),
                Command::Adopt(shared) => {
                    if let Some(view) = shared.upgrade().map(|shared| shared.id()) {
                        self.views.insert(view, shared);
                    }
                }
                Command::Forget(view) => {
                    self.views.remove(&view);
                    self.surfaces.remove(&view);
                }
                Command::Released {
                    view,
                    generation,
                    buffer,
                } => {
                    if let Some(surface) = self
                        .surfaces
                        .get_mut(&view)
                        .filter(|surface| surface.generation() == generation)
                    {
                        surface.release(buffer);
                        if let Err(error) = surface.flush() {
                            tracing::warn!(%error, view, "engine surface failed");
                            self.surfaces.remove(&view);
                        }
                    }
                }
                Command::Gpu(gpu) => self.gpu = gpu,
                Command::Stop => return Flow::Stop,
            }
        }
        Flow::Continue
    }

    fn serve_socket(&mut self, revents: PollFlags) -> Flow {
        if revents.intersects(PollFlags::IN | PollFlags::HUP | PollFlags::ERR) {
            loop {
                let decoded = match self.inbox.receive(self.socket.as_fd()) {
                    Ok(Receipt::Packet { bytes, fds }) => GeckoMessage::decode(bytes, fds),
                    Ok(Receipt::Drained) => break,
                    Ok(Receipt::Closed) => return Flow::Stop,
                    Err(error) => {
                        tracing::info!(%error, "engine display channel failed");
                        return Flow::Stop;
                    }
                };
                match decoded {
                    Ok(message) => self.handle(message),
                    Err(error) => {
                        tracing::error!(%error, "engine sent a malformed display packet");
                        return Flow::Stop;
                    }
                }
            }
        }
        Flow::Continue
    }

    fn serve_surface(&mut self, view: ViewId, revents: PollFlags) {
        let Some(surface) = self.surfaces.get_mut(&view) else {
            return;
        };
        let served = match revents.intersects(PollFlags::IN | PollFlags::HUP | PollFlags::ERR) {
            true => surface.receive(&mut self.inbox),
            false => surface.flush(),
        };
        if let Err(error) = served {
            tracing::debug!(%error, view, "engine surface ended");
            self.surfaces.remove(&view);
        }
    }

    fn advance_surface(&mut self, view: ViewId) {
        let Some(surface) = self.surfaces.get_mut(&view) else {
            return;
        };
        if let Err(error) = surface.advance() {
            tracing::debug!(%error, view, "engine surface ended");
            self.surfaces.remove(&view);
        }
    }

    fn shared(&self, view: ViewId) -> Option<Arc<ViewShared>> {
        self.views.get(&view)?.upgrade()
    }

    fn handle(&mut self, message: GeckoMessage) {
        match message {
            GeckoMessage::ViewCreated { view } => {
                let Some(shared) = self.shared(view) else {
                    return;
                };
                let desired = {
                    let mut state = shared.state();
                    state.attached = true;
                    state.desired
                };
                self.hub.send_changes(view, None, desired);
            }
            GeckoMessage::ViewDestroyed { view } => {
                self.surfaces.remove(&view);
                self.change(view, |state| {
                    state.attached = false;
                    replace(&mut state.want_frames, false)
                });
            }
            GeckoMessage::Surface { view, socket } => self.attach_surface(view, socket),
            GeckoMessage::WantFrames { view, wanted } => {
                self.change(view, |state| replace(&mut state.want_frames, wanted));
            }
            GeckoMessage::Cursor { view, name } => {
                let shape = CursorShape::from_css(&name).unwrap_or_default();
                self.change(view, |state| {
                    if matches!(state.cursor, Cursor::Named(current) if current == shape) {
                        return false;
                    }
                    state.cursor = Cursor::Named(shape);
                    true
                });
            }
            GeckoMessage::CursorImage {
                view,
                image,
                pixels,
            } => match read_image(pixels.as_fd(), image.width, image.height) {
                Ok(rgba) => {
                    let feed = Feed::new();
                    feed.show(image.width, image.height, rgba);
                    self.change(view, |state| {
                        state.cursor = Cursor::Image { feed, image };
                        true
                    });
                }
                Err(error) => tracing::debug!(%error, "failed to read an engine cursor"),
            },
            GeckoMessage::TextInputState { view, input } => {
                self.change(view, |state| replace(&mut state.text_input, input));
            }
            GeckoMessage::Caret { view, rect } => {
                self.change(view, |state| replace(&mut state.caret, Some(rect)));
            }
            GeckoMessage::FullscreenRequest { view, fullscreen } => {
                (self.notify)(DisplayEvent::FullscreenRequested { view, fullscreen });
            }
            GeckoMessage::FocusRequest { view } => {
                (self.notify)(DisplayEvent::FocusRequested { view });
            }
            GeckoMessage::PointerLock { view, locked } => {
                self.change(view, |state| replace(&mut state.locked, locked));
            }
            GeckoMessage::SelectionOffer {
                kind,
                serial,
                mimes,
            } => self.selections.offer(&self.hub, kind, serial, mimes),
            GeckoMessage::SelectionWithdraw { kind, serial } => self.selections.clear(kind, serial),
            GeckoMessage::SelectionRead { kind, mime, fd } => self.selections.read(kind, mime, fd),
            GeckoMessage::DragStart {
                view,
                serial,
                mimes,
                actions,
                icon,
            } => {
                if let Some(shared) = self.shared(view) {
                    drag::outgoing(&shared, serial, mimes, actions, icon);
                }
            }
            GeckoMessage::DragStatus { view, action } => {
                self.change(view, |state| replace(&mut state.drop_action, action));
            }
            GeckoMessage::DragRead { serial, mime, fd } => {
                drag::serve_drop(&self.hub, serial, mime, fd);
            }
            GeckoMessage::DragFinish { serial } => {
                self.hub.drags().finish(serial);
                for shared in self.views.values().filter_map(Weak::upgrade) {
                    shared.change(|state| {
                        let finished = state
                            .drag
                            .as_ref()
                            .is_some_and(|drag| drag.serial == serial);
                        if finished {
                            state.drag = None;
                        }
                        finished
                    });
                }
            }
        }
    }

    fn change(&self, view: ViewId, change: impl FnOnce(&mut ViewState) -> bool) {
        if let Some(shared) = self.shared(view) {
            shared.change(change);
        }
    }

    fn attach_surface(&mut self, view: ViewId, socket: OwnedFd) {
        if let Err(error) = rustix::io::ioctl_fionbio(&socket, true) {
            tracing::warn!(%error, view, "failed to configure an engine surface");
            return;
        }
        self.generation += 1;
        let mut surface = Surface::new(
            view,
            self.views.get(&view).cloned().unwrap_or_default(),
            Arc::clone(&self.hub),
            socket,
            self.generation,
            self.gpu.as_ref(),
        );
        if let Err(error) = surface.flush() {
            tracing::warn!(%error, view, "engine surface failed");
            return;
        }
        self.surfaces.insert(view, surface);
    }
}

fn writable(flags: PollFlags, pending: bool) -> PollFlags {
    match pending {
        true => flags | PollFlags::OUT,
        false => flags,
    }
}
