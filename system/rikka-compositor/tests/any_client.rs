use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::io::{ErrorKind, IoSlice, Read};
use std::mem::MaybeUninit;
use std::net::Shutdown;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::rc::Rc;

use rikka_compositor::{Extent, Injected};
use rikka_test_property::{Property, Source, StateMachine};
use rikka_wayland_client::Global;
use rikka_wayland_scanner::{Arg, ArgKind, Message};
use rustix::fs::{MemfdFlags, ftruncate, memfd_create};
use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};

use crate::common::protocols::Protocols;
use crate::common::{BTN_LEFT, Harness, PATIENCE};

const EXTENT: Extent = Extent {
    width: 320,
    height: 240,
};

const DISPLAY: u32 = 1;
const REGISTRY: u32 = 2;
const HEADER: usize = 8;
const TRIES: usize = 8;
const SETTLING_TURNS: usize = 3;

const ALWAYS_BOUND: [&str; 6] = [
    "wl_compositor",
    "wl_subcompositor",
    "wl_shm",
    "xdg_wm_base",
    "wl_seat",
    "wp_viewporter",
];

const LOCKS_THE_SESSION: &str = "ext_session_lock_manager_v1";

const INPUT: [&str; 3] = ["wl_pointer", "wl_keyboard", "wl_touch"];

const AWKWARD: [i32; 12] = [
    0,
    1,
    -1,
    2,
    10,
    64,
    1000,
    65_535,
    -40,
    i32::MAX,
    i32::MIN,
    i32::MAX - 1,
];

#[derive(Clone, Copy, Debug)]
enum File {
    Memory(u64),
    Null,
    Pipe,
    Socket,
}

impl File {
    fn open(self) -> OwnedFd {
        match self {
            File::Memory(length) => {
                let memory = memfd_create("any-client", MemfdFlags::CLOEXEC).expect("memory");
                ftruncate(&memory, length).expect("memory grows");
                memory
            }
            File::Null => std::fs::File::open("/dev/null").expect("a device").into(),
            File::Pipe => std::io::pipe().expect("a pipe").1.into(),
            File::Socket => UnixStream::pair().expect("a socket").0.into(),
        }
    }
}

#[derive(Clone)]
struct Request {
    object: u32,
    opcode: u16,
    called: String,
    body: Vec<u8>,
    files: Vec<File>,
    made: Vec<(u32, String, u32)>,
    destroys: bool,
}

impl std::fmt::Debug for Request {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let words: Vec<i32> = self
            .body
            .as_chunks::<4>()
            .0
            .iter()
            .map(|bytes| i32::from_ne_bytes(*bytes))
            .collect();
        write!(
            formatter,
            "{}@{}{words:?}{:?}",
            self.called, self.object, self.files
        )
    }
}

#[derive(Debug)]
enum Operation {
    Send(Vec<Request>),
    Window {
        width: i32,
        height: i32,
    },
    Popup {
        parent: u32,
        positioner: [i32; 6],
    },
    Paint {
        surface: u32,
        width: i32,
        height: i32,
    },
    Point(Vec<Injected>),
    Sync,
}

struct Object {
    interface: String,
    version: u32,
}

struct Bench {
    harness: Harness,
    protocols: Protocols,
    globals: Vec<Global>,
}

thread_local! {
    static BENCH: RefCell<Option<Rc<Bench>>> = const { RefCell::new(None) };
}

fn bench(windows: &str) -> Rc<Bench> {
    BENCH.with_borrow_mut(|bench| {
        Rc::clone(bench.get_or_insert_with(|| {
            let harness = Harness::full(EXTENT, &[("rikka.windows", windows)]);
            let globals =
                rikka_test_display::Client::<()>::connect_to(harness.socket(), |_| {}).globals();
            Rc::new(Bench {
                harness,
                protocols: Protocols::read(),
                globals,
            })
        }))
    })
}

struct AnyClient {
    bench: Rc<Bench>,
    stream: UnixStream,
    objects: BTreeMap<u32, Object>,
    next: u32,
    serials: HashMap<String, u32>,
    unread: Vec<u8>,
    lives: u32,
}

impl Drop for AnyClient {
    fn drop(&mut self) {
        let _ = self.stream.shutdown(Shutdown::Both);
        let survived = (0..SETTLING_TURNS).all(|_| self.bench.harness.is_running());
        if survived {
            return;
        }
        BENCH.with_borrow_mut(|bench| *bench = None);
        assert!(std::thread::panicking(), "the compositor went down");
    }
}

struct Body {
    bytes: Vec<u8>,
    files: Vec<File>,
}

impl Body {
    fn new() -> Body {
        Body {
            bytes: Vec::new(),
            files: Vec::new(),
        }
    }

    fn word(&mut self, word: u32) {
        self.bytes.extend_from_slice(&word.to_ne_bytes());
    }

    fn array(&mut self, bytes: &[u8]) {
        self.word(u32::try_from(bytes.len()).expect("short arrays"));
        self.bytes.extend_from_slice(bytes);
        self.bytes.resize(self.bytes.len().next_multiple_of(4), 0);
    }

    fn string(&mut self, text: &str) {
        let mut bytes: Vec<u8> = text.bytes().filter(|byte| *byte != 0).collect();
        bytes.push(0);
        self.array(&bytes);
    }
}

impl AnyClient {
    fn new(windows: &str) -> AnyClient {
        let bench = bench(windows);
        let stream = connect(&bench.harness);
        let mut client = AnyClient {
            bench,
            stream,
            objects: BTreeMap::new(),
            next: REGISTRY,
            serials: HashMap::new(),
            unread: Vec::new(),
            lives: 0,
        };
        client.greet();
        client
    }

    fn greet(&mut self) {
        self.objects.clear();
        self.unread.clear();
        self.next = REGISTRY;
        self.objects.insert(
            DISPLAY,
            Object {
                interface: "wl_display".to_owned(),
                version: 1,
            },
        );
        self.ask(DISPLAY, "get_registry", &[], &["wl_registry"]);
        for name in ALWAYS_BOUND {
            if let Some(global) = self
                .bench
                .globals
                .iter()
                .find(|global| &*global.interface == name)
            {
                let bind = self.binding(&global.clone(), self.next);
                self.send(&bind);
            }
        }
        if let Some(seat) = self.one("wl_seat") {
            self.ask(seat, "get_pointer", &[], &["wl_pointer"]);
            self.ask(seat, "get_keyboard", &[], &["wl_keyboard"]);
        }
        self.sync();
    }

    fn one(&self, interface: &str) -> Option<u32> {
        self.objects
            .iter()
            .find(|(_, object)| object.interface == interface)
            .map(|(id, _)| *id)
    }

    fn every(&self, interface: &str) -> Vec<u32> {
        self.objects
            .iter()
            .filter(|(_, object)| object.interface == interface)
            .map(|(id, _)| *id)
            .collect()
    }

    fn binding(&self, global: &Global, id: u32) -> Request {
        let mut body = Body::new();
        body.word(global.name);
        body.string(&global.interface);
        body.word(global.version);
        body.word(id);
        Request {
            object: REGISTRY,
            opcode: 0,
            called: format!("wl_registry.bind {}", global.interface),
            body: body.bytes,
            files: Vec::new(),
            made: vec![(id, global.interface.to_string(), global.version)],
            destroys: false,
        }
    }

    fn ask(&mut self, object: u32, name: &str, words: &[u32], makes: &[&str]) -> Option<u32> {
        let known = self.objects.get(&object)?;
        let (interface, version) = (known.interface.clone(), known.version);
        let first = self.next;
        let mut body = Body::new();
        let made: Vec<(u32, String, u32)> = makes
            .iter()
            .zip(first..)
            .map(|(made, id)| (id, (*made).to_owned(), version))
            .collect();
        for (id, ..) in &made {
            body.word(*id);
        }
        for word in words {
            body.word(*word);
        }
        let request = Request {
            object,
            opcode: self.bench.protocols.opcode(&interface, name),
            called: format!("{interface}.{name}"),
            body: body.bytes,
            files: Vec::new(),
            made,
            destroys: false,
        };
        let lives = self.lives;
        self.send(&request);
        (self.lives == lives).then_some(first)
    }

    fn send(&mut self, request: &Request) {
        let size = u32::try_from(HEADER + request.body.len()).expect("short requests");
        let mut bytes = request.object.to_ne_bytes().to_vec();
        bytes.extend_from_slice(&((size << 16) | u32::from(request.opcode)).to_ne_bytes());
        bytes.extend_from_slice(&request.body);
        let files: Vec<OwnedFd> = request.files.iter().map(|file| file.open()).collect();
        let borrowed: Vec<_> = files.iter().map(AsFd::as_fd).collect();
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(8))];
        let mut control = SendAncillaryBuffer::new(&mut space);
        if !borrowed.is_empty() {
            assert!(control.push(SendAncillaryMessage::ScmRights(&borrowed)));
        }
        let sent = sendmsg(
            &self.stream,
            &[IoSlice::new(&bytes)],
            &mut control,
            SendFlags::NOSIGNAL,
        );
        if sent.is_err() {
            return self.reconnect();
        }
        for (id, interface, version) in &request.made {
            self.objects.insert(
                *id,
                Object {
                    interface: interface.clone(),
                    version: *version,
                },
            );
            self.next = self.next.max(*id + 1);
        }
        if request.destroys {
            self.objects.remove(&request.object);
        }
    }

    fn reconnect(&mut self) {
        self.bench.harness.call(|_| ());
        self.stream = connect(&self.bench.harness);
        self.lives += 1;
        self.greet();
    }

    fn sync(&mut self) {
        let Some(callback) = self.ask(DISPLAY, "sync", &[], &["wl_callback"]) else {
            return;
        };
        let mut chunk = vec![0; 64 << 10];
        while self.objects.contains_key(&callback) {
            match self.stream.read(&mut chunk) {
                Ok(0) => return self.reconnect(),
                Ok(read) => {
                    self.unread.extend_from_slice(&chunk[..read]);
                    self.take_events();
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) if error.kind() == ErrorKind::ConnectionReset => {
                    return self.reconnect();
                }
                Err(error) => panic!("the compositor went silent: {error}"),
            }
        }
    }

    fn take_events(&mut self) {
        let mut at = 0;
        while let Some(header) = self.unread.get(at..at + HEADER) {
            let object = word(header, 0);
            let (opcode, size) = (word(header, 4) & 0xffff, word(header, 4) >> 16);
            let Some(message) = self.unread.get(at + HEADER..at + size as usize) else {
                break;
            };
            let message = message.to_vec();
            at += size as usize;
            self.hear(object, opcode as usize, &message);
        }
        self.unread.drain(..at);
    }

    fn hear(&mut self, object: u32, opcode: usize, message: &[u8]) {
        let Some(known) = self.objects.get(&object) else {
            return;
        };
        let (version, interface) = (known.version, known.interface.clone());
        if known.interface == "wl_callback" {
            self.objects.remove(&object);
            return;
        }
        let bench = Rc::clone(&self.bench);
        let events = &bench.protocols.interface(&interface).events;
        let Some(event) = events.get(opcode) else {
            return;
        };
        for (index, argument) in event.args.iter().enumerate() {
            let Some(value) = message.get(index * 4..index * 4 + 4) else {
                return;
            };
            let value = word(value, 0);
            match (argument.kind, &argument.interface) {
                (ArgKind::Uint, _) if argument.name == "serial" => {
                    self.serials.insert(interface.clone(), value);
                }
                (ArgKind::NewId, Some(made)) => {
                    let interface = made.clone();
                    self.objects.insert(value, Object { interface, version });
                }
                (ArgKind::String | ArgKind::Array, _) => return,
                _ => {}
            }
        }
    }

    fn request(&self, source: &mut Source) -> Option<Request> {
        let ids: Vec<u32> = self.objects.keys().copied().collect();
        let recent = source.below(ids.len()).min(source.below(ids.len()));
        let object = ids[ids.len() - 1 - recent];
        let known = &self.objects[&object];
        match known.interface.as_str() {
            "wl_display" | "wl_registry" => return None,
            "wl_shm" | "wl_shm_pool" if source.chance(0.95) => return None,
            _ => {}
        }
        let requests = &self.bench.protocols.interface(&known.interface).requests;
        if requests.is_empty() {
            return None;
        }
        let opcode = source.below(requests.len());
        let message = &requests[opcode];
        let unwanted = message.destructor && !source.chance(0.2);
        if message.since > known.version || unwanted {
            return None;
        }
        self.filled(source, object, known, u16::try_from(opcode).ok()?, message)
    }

    fn filled(
        &self,
        source: &mut Source,
        object: u32,
        known: &Object,
        opcode: u16,
        message: &Message,
    ) -> Option<Request> {
        let mut body = Body::new();
        let mut made = Vec::new();
        for argument in &message.args {
            match argument.kind {
                ArgKind::Int | ArgKind::Uint => {
                    body.word(self.number(source, argument, &known.interface));
                }
                ArgKind::Fixed => body.word(fixed(source).cast_unsigned()),
                ArgKind::String if argument.nullable && source.bool() => body.word(0),
                ArgKind::String => body.string(&text(source)),
                ArgKind::Object => body.word(self.object(source, argument)?),
                ArgKind::Array => {
                    let bytes = source.bytes(0..=16);
                    body.array(&bytes);
                }
                ArgKind::Fd => body.files.push(source.pick(&[
                    File::Memory(4096),
                    File::Memory(4096),
                    File::Memory(0),
                    File::Memory(1 << 20),
                    File::Null,
                    File::Pipe,
                    File::Socket,
                ])),
                ArgKind::NewId => {
                    let id = self.next + u32::try_from(made.len()).ok()?;
                    made.push((id, argument.interface.clone()?, known.version));
                    body.word(id);
                }
            }
        }
        Some(Request {
            object,
            opcode,
            called: format!("{}.{}", known.interface, message.name),
            body: body.bytes,
            files: body.files,
            made,
            destroys: message.destructor,
        })
    }

    fn number(&self, source: &mut Source, argument: &Arg, interface: &str) -> u32 {
        if argument.name == "serial" && source.chance(0.9) {
            return self.serial(interface, source.pick(&INPUT));
        }
        let choices = self.bench.protocols.choices(interface, argument);
        if !choices.is_empty() && source.chance(0.95) {
            return source.pick(choices);
        }
        let number: i32 = match source.chance(0.7) {
            true => source.int(1..=400),
            false => source.pick(&AWKWARD),
        };
        number.cast_unsigned()
    }

    fn object(&self, source: &mut Source, argument: &Arg) -> Option<u32> {
        if argument.nullable && source.chance(0.2) {
            return Some(0);
        }
        let fitting: Vec<u32> = self
            .objects
            .iter()
            .filter(|(_, object)| match &argument.interface {
                Some(interface) => object.interface == *interface,
                None => true,
            })
            .map(|(id, _)| *id)
            .collect();
        match fitting.is_empty() {
            true if argument.nullable => Some(0),
            true => None,
            false => Some(fitting[source.below(fitting.len())]),
        }
    }

    fn serial(&self, interface: &str, input: &str) -> u32 {
        self.serials
            .get(interface)
            .or_else(|| self.serials.get(input))
            .copied()
            .unwrap_or_default()
    }

    fn popup(&mut self, parent: u32, positioner: [i32; 6]) -> Option<()> {
        let (compositor, base) = (self.one("wl_compositor")?, self.one("xdg_wm_base")?);
        let [width, height, x, y, wide, high] = positioner.map(i32::cast_unsigned);
        let place = self.ask(base, "create_positioner", &[], &["xdg_positioner"])?;
        self.ask(place, "set_size", &[width, height], &[])?;
        self.ask(place, "set_anchor_rect", &[x, y, wide, high], &[])?;
        let surface = self.ask(compositor, "create_surface", &[], &["wl_surface"])?;
        let xdg = self.ask(base, "get_xdg_surface", &[surface], &["xdg_surface"])?;
        self.ask(xdg, "get_popup", &[parent, place], &["xdg_popup"])?;
        self.configured(surface, xdg, positioner[0], positioner[1])
    }

    fn configured(&mut self, surface: u32, xdg: u32, width: i32, height: i32) -> Option<()> {
        self.ask(surface, "commit", &[], &[])?;
        let lives = self.lives;
        self.sync();
        if self.lives != lives {
            return None;
        }
        let serial = self.serial("xdg_surface", "");
        self.ask(xdg, "ack_configure", &[serial], &[])?;
        self.paint(surface, width, height)
    }

    fn window(&mut self, width: i32, height: i32) -> Option<()> {
        let (compositor, base) = (self.one("wl_compositor")?, self.one("xdg_wm_base")?);
        let surface = self.ask(compositor, "create_surface", &[], &["wl_surface"])?;
        let xdg = self.ask(base, "get_xdg_surface", &[surface], &["xdg_surface"])?;
        self.ask(xdg, "get_toplevel", &[], &["xdg_toplevel"])?;
        self.configured(surface, xdg, width, height)
    }

    fn paint(&mut self, surface: u32, width: i32, height: i32) -> Option<()> {
        let shm = self.one("wl_shm")?;
        let lives = self.lives;
        let (stride, pool) = (width * 4, self.next);
        let length = stride * height;
        let mut body = Body::new();
        body.word(pool);
        body.word(length.cast_unsigned());
        self.send(&Request {
            object: shm,
            opcode: self.bench.protocols.opcode("wl_shm", "create_pool"),
            called: "wl_shm.create_pool".to_owned(),
            body: body.bytes,
            files: vec![File::Memory(u64::from(length.unsigned_abs()))],
            made: vec![(pool, "wl_shm_pool".to_owned(), 1)],
            destroys: false,
        });
        if self.lives != lives {
            return None;
        }
        let words = [0, width, height, stride, 0].map(i32::cast_unsigned);
        let buffer = self.ask(pool, "create_buffer", &words, &["wl_buffer"])?;
        self.ask(surface, "attach", &[buffer, 0, 0], &[])?;
        let whole = [0, 0, width, height].map(i32::cast_unsigned);
        self.ask(surface, "damage", &whole, &[])?;
        self.ask(surface, "commit", &[], &[])?;
        Some(())
    }
}

fn connect(harness: &Harness) -> UnixStream {
    let stream = UnixStream::connect(harness.socket()).expect("the compositor listens");
    stream
        .set_read_timeout(Some(PATIENCE))
        .expect("reads can time out");
    stream
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_ne_bytes(bytes[at..at + 4].try_into().expect("four bytes"))
}

fn fixed(source: &mut Source) -> i32 {
    match source.chance(0.7) {
        true => source.int(0..=400) * 256,
        false => source.pick(&AWKWARD),
    }
}

fn text(source: &mut Source) -> String {
    match source.bool() {
        true => source
            .pick(&["", "text/plain", "text/plain;charset=utf-8", "org.rikka.A"])
            .to_owned(),
        false => source.string(0..=8),
    }
}

fn injected(source: &mut Source) -> Vec<Injected> {
    let to = Injected::PointerTo {
        x: source.float(0.0..=320.0),
        y: source.float(0.0..=240.0),
    };
    let pressed = source.bool();
    let button = Injected::Button {
        code: BTN_LEFT,
        pressed,
    };
    match source.below(3) {
        0 => vec![to],
        1 => vec![to, button],
        _ => vec![
            Injected::Key { code: 30, pressed },
            Injected::Key {
                code: 30,
                pressed: false,
            },
        ],
    }
}

fn side(source: &mut Source) -> i32 {
    source.int(1..=200)
}

impl StateMachine for AnyClient {
    type Operation = Operation;

    fn operation(&self, source: &mut Source) -> Operation {
        match source.below(20) {
            0 | 1 => Operation::Sync,
            2 => Operation::Window {
                width: side(source),
                height: side(source),
            },
            3 | 4 => {
                let surfaces = self.every("wl_surface");
                match surfaces.is_empty() {
                    true => Operation::Sync,
                    false => Operation::Paint {
                        surface: surfaces[source.below(surfaces.len())],
                        width: side(source),
                        height: side(source),
                    },
                }
            }
            5 => Operation::Point(injected(source)),
            8 => {
                let parents = self.every("xdg_surface");
                match parents.is_empty() {
                    true => Operation::Sync,
                    false => Operation::Popup {
                        parent: parents[source.below(parents.len())],
                        positioner: std::array::from_fn(|_| side(source)),
                    },
                }
            }
            6 | 7 => {
                let global = &self.bench.globals[source.below(self.bench.globals.len())];
                match &*global.interface == LOCKS_THE_SESSION {
                    true => Operation::Sync,
                    false => Operation::Send(vec![self.binding(global, self.next)]),
                }
            }
            _ => (0..TRIES)
                .find_map(|_| self.request(source))
                .map_or(Operation::Sync, |request| Operation::Send(vec![request])),
        }
    }

    fn apply(&mut self, operation: &Operation) {
        match operation {
            Operation::Send(requests) => {
                for request in requests {
                    self.send(request);
                }
            }
            Operation::Window { width, height } => {
                self.window(*width, *height);
            }
            Operation::Popup { parent, positioner } => {
                self.popup(*parent, *positioner);
            }
            Operation::Paint {
                surface,
                width,
                height,
            } => {
                self.paint(*surface, *width, *height);
            }
            Operation::Point(injected) => self.bench.harness.inject(injected),
            Operation::Sync => self.sync(),
        }
    }
}

fn survives_any_client(windows: &str) {
    Property::new()
        .cases(48)
        .steps(1..=80)
        .check_machine(|| AnyClient::new(windows));
}

#[test]
fn no_client_brings_floating_windows_down() {
    survives_any_client("layout = \"floating\"\n");
}

#[test]
fn no_client_brings_tiled_windows_down() {
    survives_any_client("layout = \"tiling\"\n");
}

#[test]
fn no_client_brings_scrolling_windows_down() {
    survives_any_client("layout = \"tiling\"\nscrolling = true\n");
}
