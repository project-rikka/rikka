use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use rikka_compositor::{Extent, Injected};
use rikka_test_property::{Property, Source};
use x11rb::connection::Connection as _;
use x11rb::errors::ReplyError;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ClientMessageData, ClientMessageEvent, ConfigureWindowAux, ConnectionExt as _,
    CreateWindowAux, EventMask, PropMode, StackMode, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;

use crate::common::{BTN_LEFT, Harness};

const EXTENT: Extent = Extent {
    width: 320,
    height: 240,
};

const SETTLING_TURNS: usize = 4;
const SETTLING_PAUSE: Duration = Duration::from_millis(2);

const NAMES: [&str; 41] = [
    "WM_PROTOCOLS",
    "WM_DELETE_WINDOW",
    "WM_TAKE_FOCUS",
    "WM_STATE",
    "WM_CHANGE_STATE",
    "WM_NAME",
    "WM_CLASS",
    "WM_HINTS",
    "WM_NORMAL_HINTS",
    "WM_TRANSIENT_FOR",
    "WM_CLIENT_LEADER",
    "WM_WINDOW_ROLE",
    "UTF8_STRING",
    "_NET_SYSTEM_TRAY_OPCODE",
    "_XEMBED",
    "_NET_ACTIVE_WINDOW",
    "_NET_WM_NAME",
    "_NET_WM_PID",
    "_NET_STARTUP_ID",
    "_NET_WM_MOVERESIZE",
    "_NET_REQUEST_FRAME_EXTENTS",
    "_NET_WM_WINDOW_OPACITY",
    "_NET_WM_STATE",
    "_NET_WM_STATE_MODAL",
    "_NET_WM_STATE_MAXIMIZED_VERT",
    "_NET_WM_STATE_MAXIMIZED_HORZ",
    "_NET_WM_STATE_FULLSCREEN",
    "_NET_WM_STATE_HIDDEN",
    "_NET_WM_STATE_ABOVE",
    "_NET_WM_WINDOW_TYPE",
    "_NET_WM_WINDOW_TYPE_DIALOG",
    "_NET_WM_WINDOW_TYPE_SPLASH",
    "_NET_WM_WINDOW_TYPE_POPUP_MENU",
    "_MOTIF_WM_HINTS",
    "WL_SURFACE_SERIAL",
    "CLIPBOARD",
    "TARGETS",
    "XdndAware",
    "XdndEnter",
    "XdndPosition",
    "XdndDrop",
];

const AWKWARD: [u32; 8] = [0, 1, 2, 64, 0x8000, 0x7fff_ffff, 0x8000_0000, 0xffff_ffff];

#[derive(Debug)]
struct Area {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

#[derive(Debug)]
enum Step {
    Create {
        area: Area,
        unmanaged: bool,
    },
    Map(usize),
    Unmap(usize),
    Destroy(usize),
    Configure {
        window: usize,
        area: Area,
        above: bool,
    },
    Name {
        window: usize,
        name: usize,
        kind: usize,
        words: Vec<Value>,
    },
    Raw {
        window: usize,
        name: usize,
        bytes: Vec<u8>,
    },
    Tell {
        window: usize,
        name: usize,
        to_root: bool,
        words: [Value; 5],
    },
    Reparent {
        window: usize,
        into: usize,
    },
    Own {
        window: usize,
        name: usize,
    },
    Ask {
        window: usize,
        name: usize,
        target: usize,
    },
    Input(Vec<Injected>),
    Sync,
}

#[derive(Clone, Copy, Debug)]
enum Value {
    Number(u32),
    Name(usize),
    Window(usize),
}

fn extent(source: &mut Source) -> u32 {
    match source.chance(0.85) {
        true => source.int(1..=400),
        false => source.pick(&[0, 1, 0x7fff, 0x8000, 0xffff]),
    }
}

fn place(source: &mut Source) -> i32 {
    match source.chance(0.85) {
        true => source.int(-50..=350),
        false => source.pick(&[i32::from(i16::MIN), i32::from(i16::MAX), 0]),
    }
}

fn area(source: &mut Source) -> Area {
    Area {
        x: place(source),
        y: place(source),
        width: extent(source),
        height: extent(source),
    }
}

fn value(source: &mut Source) -> Value {
    match source.below(4) {
        0 => Value::Name(source.below(NAMES.len())),
        1 => Value::Window(source.below(8)),
        2 => Value::Number(source.pick(&AWKWARD)),
        _ => Value::Number(source.int(0..=0x3ff)),
    }
}

fn step(source: &mut Source) -> Step {
    let window = source.below(8);
    let name = source.below(NAMES.len());
    match source.below(20) {
        0 | 1 => Step::Sync,
        2 | 3 => Step::Create {
            area: area(source),
            unmanaged: source.chance(0.3),
        },
        4..=6 => Step::Map(window),
        7 => Step::Unmap(window),
        8 => Step::Destroy(window),
        9 | 10 => Step::Configure {
            window,
            area: area(source),
            above: source.bool(),
        },
        11..=13 => Step::Name {
            window,
            name,
            kind: source.below(4),
            words: source.vec(0..=20, value),
        },
        14 => Step::Raw {
            window,
            name,
            bytes: source.bytes(0..=40),
        },
        15 | 16 => Step::Tell {
            window,
            name,
            to_root: source.chance(0.8),
            words: std::array::from_fn(|_| value(source)),
        },
        17 => match source.below(3) {
            0 => Step::Reparent {
                window,
                into: source.below(8),
            },
            1 => Step::Own { window, name },
            _ => Step::Ask {
                window,
                name,
                target: source.below(NAMES.len()),
            },
        },
        _ => {
            let to = Injected::PointerTo {
                x: source.float(0.0..=320.0),
                y: source.float(0.0..=240.0),
            };
            let button = Injected::Button {
                code: BTN_LEFT,
                pressed: source.bool(),
            };
            Step::Input(vec![to, button])
        }
    }
}

struct X11Client {
    connection: RustConnection,
    root: Window,
    depth: u8,
    visual: u32,
    atoms: Vec<Atom>,
    windows: Vec<Window>,
}

impl X11Client {
    fn connect(harness: &Harness) -> Result<X11Client, ReplyError> {
        let (connection, screen) = harness.x11();
        let shown = &connection.setup().roots[screen];
        let (root, depth, visual) = (shown.root, shown.root_depth, shown.root_visual);
        let atoms = NAMES
            .iter()
            .map(|name| connection.intern_atom(false, name.as_bytes()))
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .map(|cookie| Ok(cookie.reply()?.atom))
            .collect::<Result<Vec<_>, ReplyError>>()?;
        Ok(X11Client {
            connection,
            root,
            depth,
            visual,
            atoms,
            windows: Vec::new(),
        })
    }

    fn window(&self, at: usize) -> Window {
        match self.windows.is_empty() {
            true => self.root,
            false => self.windows[at % self.windows.len()],
        }
    }

    fn word(&self, value: Value) -> u32 {
        match value {
            Value::Number(number) => number,
            Value::Name(name) => self.atoms[name],
            Value::Window(at) => self.window(at),
        }
    }

    fn take(&mut self, step: &Step) -> Result<(), ReplyError> {
        let connection = &self.connection;
        match *step {
            Step::Create {
                ref area,
                unmanaged,
            } => {
                let window = connection
                    .generate_id()
                    .expect("window ids are not used up");
                connection.create_window(
                    self.depth,
                    window,
                    self.root,
                    area.x as i16,
                    area.y as i16,
                    area.width as u16,
                    area.height as u16,
                    0,
                    WindowClass::INPUT_OUTPUT,
                    self.visual,
                    &CreateWindowAux::new()
                        .background_pixel(0x00ff_0000)
                        .override_redirect(u32::from(unmanaged)),
                )?;
                self.windows.push(window);
            }
            Step::Map(window) => {
                connection.map_window(self.window(window))?;
            }
            Step::Unmap(window) => {
                connection.unmap_window(self.window(window))?;
            }
            Step::Destroy(window) => {
                let window = self.window(window);
                if window != self.root {
                    connection.destroy_window(window)?;
                    self.windows.retain(|known| *known != window);
                }
            }
            Step::Configure {
                window,
                ref area,
                above,
            } => {
                connection.configure_window(
                    self.window(window),
                    &ConfigureWindowAux::new()
                        .x(area.x)
                        .y(area.y)
                        .width(area.width)
                        .height(area.height)
                        .stack_mode(match above {
                            true => StackMode::ABOVE,
                            false => StackMode::BELOW,
                        }),
                )?;
            }
            Step::Name {
                window,
                name,
                kind,
                ref words,
            } => {
                let kind = [
                    AtomEnum::ATOM,
                    AtomEnum::CARDINAL,
                    AtomEnum::WINDOW,
                    AtomEnum::ANY,
                ][kind];
                let kind = match kind {
                    AtomEnum::ANY => self.atoms[name],
                    known => known.into(),
                };
                let bytes: Vec<u8> = words
                    .iter()
                    .flat_map(|word| self.word(*word).to_ne_bytes())
                    .collect();
                connection.change_property(
                    PropMode::REPLACE,
                    self.window(window),
                    self.atoms[name],
                    kind,
                    32,
                    u32::try_from(words.len()).expect("few words"),
                    &bytes,
                )?;
            }
            Step::Raw {
                window,
                name,
                ref bytes,
            } => {
                connection.change_property(
                    PropMode::REPLACE,
                    self.window(window),
                    self.atoms[name],
                    AtomEnum::STRING,
                    8,
                    u32::try_from(bytes.len()).expect("few bytes"),
                    bytes,
                )?;
            }
            Step::Tell {
                window,
                name,
                to_root,
                words,
            } => {
                let window = self.window(window);
                let words = words.map(|word| self.word(word));
                let message = ClientMessageEvent::new(
                    32,
                    window,
                    self.atoms[name],
                    ClientMessageData::from(words),
                );
                let to = if to_root { self.root } else { window };
                let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
                connection.send_event(false, to, mask, message)?;
            }
            Step::Reparent { window, into } => {
                connection.reparent_window(self.window(window), self.window(into), 3, 3)?;
            }
            Step::Own { window, name } => {
                connection.set_selection_owner(
                    self.window(window),
                    self.atoms[name],
                    x11rb::CURRENT_TIME,
                )?;
            }
            Step::Ask {
                window,
                name,
                target,
            } => {
                connection.convert_selection(
                    self.window(window),
                    self.atoms[name],
                    self.atoms[target],
                    self.atoms[name],
                    x11rb::CURRENT_TIME,
                )?;
            }
            Step::Input(_) => {}
            Step::Sync => {
                connection.get_input_focus()?.reply()?;
                while connection.poll_for_event()?.is_some() {}
            }
        }
        Ok(())
    }
}

thread_local! {
    static HARNESS: RefCell<Option<Rc<Harness>>> = const { RefCell::new(None) };
}

fn harness() -> Rc<Harness> {
    HARNESS.with_borrow_mut(|harness| {
        Rc::clone(harness.get_or_insert_with(|| Rc::new(Harness::full(EXTENT, &[]))))
    })
}

fn assert_running(harness: &Harness) {
    for _ in 0..SETTLING_TURNS {
        std::thread::sleep(SETTLING_PAUSE);
        if !harness.is_running() {
            HARNESS.with_borrow_mut(|harness| *harness = None);
            panic!("the compositor went down");
        }
    }
}

#[test]
fn no_x11_client_brings_the_compositor_down() {
    Property::new().cases(48).check(
        |source| source.vec(1..=60, step),
        |steps| {
            let harness = harness();
            let mut client = X11Client::connect(&harness).expect("Xwayland answers");
            for step in &steps {
                if let Step::Input(injected) = step {
                    if !harness.is_running() {
                        break;
                    }
                    harness.inject(injected);
                } else if let Err(ReplyError::ConnectionError(_)) = client.take(step) {
                    break;
                }
            }
            let _ = client.take(&Step::Sync);
            assert_running(&harness);
            drop(client);
            assert_running(&harness);
        },
    );
}
