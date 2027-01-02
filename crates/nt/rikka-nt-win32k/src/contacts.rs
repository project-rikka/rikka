use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use rikka_nt_abi::Plain;
use rikka_nt_kernel::subsystem::performance_counter;
use rikka_nt_measures::contact::{
    Phase, Step, button_change, flag, himetric, mouse_step, touch_marks,
};
use rikka_nt_shared::{Mutex, Private};
use rikka_wayland_client::wl_seat::WlSeat;
use rikka_wayland_client::wl_touch::{self, WlTouch};

use crate::activation;
use crate::geometry::{Point, Rect};
use crate::input::{Button, WM_LBUTTONDOWN, WM_MOUSEHWHEEL, WM_MOUSEWHEEL, deliver};
use crate::layout::server_info;
use crate::low_level::{self, Action};
use crate::messages::{Input, Message, Offer, Verdict, WM_MOUSEMOVE, call_window, milliseconds};
use crate::mouse::packed;
use crate::raw::MOUSE_HANDLE;
use crate::session::Session;
use crate::threads::ThreadState;

const WM_TOUCH: u32 = 0x0240;
const WM_POINTERUPDATE: u32 = 0x0245;
const WM_POINTERDOWN: u32 = 0x0246;
const WM_POINTERUP: u32 = 0x0247;
const WM_POINTERENTER: u32 = 0x0249;
const WM_POINTERLEAVE: u32 = 0x024a;
const WM_POINTERACTIVATE: u32 = 0x024b;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u32)]
pub(crate) enum Tool {
    Touch = 2,
    Pen = 3,
}

impl Tool {
    pub(crate) fn of(kind: u32) -> Option<Self> {
        match kind {
            2 => Some(Self::Touch),
            3 => Some(Self::Pen),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub(crate) struct PointerInfo {
    pub(crate) kind: u32,
    pub(crate) identifier: u32,
    pub(crate) frame: u32,
    pub(crate) flags: u32,
    pub(crate) device: u64,
    pub(crate) window: u64,
    pub(crate) point: Point,
    pub(crate) himetric: Point,
    pub(crate) raw_point: Point,
    pub(crate) raw_himetric: Point,
    pub(crate) time: u32,
    pub(crate) history: u32,
    pub(crate) data: i32,
    pub(crate) keys: u32,
    pub(crate) counter: u64,
    pub(crate) change: u32,
    pub(crate) padding: u32,
}

unsafe impl Plain for PointerInfo {}

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub(crate) struct Details(pub(crate) [u32; 12]);

unsafe impl Plain for Details {}

impl Details {
    fn of_area(area: Rect) -> Self {
        let sides = [area.left, area.top, area.right, area.bottom].map(|side| side as u32);
        let mut details = [0; 12];
        details[2..6].copy_from_slice(&sides);
        details[6..10].copy_from_slice(&sides);
        Self(details)
    }
}

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub(crate) struct ToolInfo {
    pub(crate) pointer: PointerInfo,
    pub(crate) details: Details,
}

unsafe impl Plain for ToolInfo {}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(crate) struct Touch {
    x: i32,
    y: i32,
    device: u64,
    identifier: u32,
    marks: u32,
    mask: u32,
    time: u32,
    extra: u64,
    size: [u32; 2],
}

unsafe impl Plain for Touch {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Source {
    Screen(u32),
    Program(u64),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Sample {
    pub(crate) identifier: u32,
    pub(crate) flags: u32,
    pub(crate) point: Point,
    pub(crate) details: Details,
}

#[derive(Debug, Default)]
pub(crate) struct Frame {
    pub(crate) pointers: Vec<ToolInfo>,
}

#[derive(Clone, Debug)]
pub(crate) struct Told {
    pub(crate) window: u32,
    number: u32,
    identifier: u32,
    frames: VecDeque<Arc<Frame>>,
}

#[derive(Clone, Copy, Debug)]
struct Contact {
    pointer: u32,
    phase: Phase,
    window: u32,
    point: Point,
    details: Details,
}

#[derive(Clone, Copy, Debug)]
struct Player {
    process: u32,
    tool: Tool,
    most: u32,
}

#[derive(Debug, Default)]
struct State {
    contacts: HashMap<Source, BTreeMap<u32, Contact>>,
    players: HashMap<u64, Player>,
    last_pointer: u16,
    last_frame: u32,
    last_player: u64,
}

#[derive(Debug, Default)]
pub(crate) struct Contacts {
    state: Mutex<State>,
    has_screen: AtomicBool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Senseless;

fn dots(session: &Session) -> u32 {
    session.dots().0.into()
}

pub(crate) const MOST_FINGERS: u16 = 10;
pub(crate) const SCREEN_DEVICE: u64 = 0x1_0001;
const FIRST_PLAYER: u64 = 0x2_0001;

impl Source {
    pub(crate) fn device(self) -> u64 {
        match self {
            Self::Screen(_) => SCREEN_DEVICE,
            Self::Program(device) => device,
        }
    }
}

impl Contacts {
    pub(crate) fn add_player(&self, process: u32, tool: Tool, most: u32) -> u64 {
        const STEP: u64 = 2;
        let mut state = self.state.lock();
        state.last_player = (state.last_player + STEP).max(FIRST_PLAYER);
        let device = state.last_player;
        let player = Player {
            process,
            tool,
            most,
        };
        state.players.insert(device, player);
        device
    }

    pub(crate) fn remove_player(&self, session: &Session, process: u32, device: u64) -> bool {
        let is_known = {
            let mut state = self.state.lock();
            let is_own = |player: &Player| player.process == process;
            state.players.get(&device).is_some_and(is_own)
                && state.players.remove(&device).is_some()
        };
        if is_known {
            self.cancel(session, Source::Program(device));
        }
        is_known
    }

    pub(crate) fn note_screen(&self, session: &Session) {
        const DIGITIZER: usize = 94;
        const MOST_TOUCHES: usize = 95;
        const INTEGRATED_TOUCH: u32 = 0x01;
        const SEVERAL: u32 = 0x40;
        const IS_READY: u32 = 0x80;
        self.has_screen.store(true, Ordering::Relaxed);
        let put = |index: usize, value: u32| {
            session.shared.put(server_info::METRICS + index * 4, value);
        };
        put(DIGITIZER, INTEGRATED_TOUCH | SEVERAL | IS_READY);
        put(MOST_TOUCHES, MOST_FINGERS.into());
    }

    pub(crate) fn has_screen(&self) -> bool {
        self.has_screen.load(Ordering::Relaxed)
    }

    pub(crate) fn any_player(&self, device: u64) -> Option<(Tool, u32)> {
        let state = self.state.lock();
        let player = state.players.get(&device)?;
        Some((player.tool, player.most))
    }

    pub(crate) fn player(&self, process: u32, device: u64) -> Option<(Tool, u32)> {
        let state = self.state.lock();
        let player = state.players.get(&device)?;
        (player.process == process).then_some((player.tool, player.most))
    }

    pub(crate) fn forget_process(&self, session: &Session, process: u32) {
        let gone: Vec<u64> = {
            let state = self.state.lock();
            let own = state.players.iter();
            own.filter(|(_, player)| player.process == process)
                .map(|(device, _)| *device)
                .collect()
        };
        for device in gone {
            self.remove_player(session, process, device);
        }
    }

    pub(crate) fn cancel(&self, session: &Session, source: Source) {
        let left: Vec<Sample> = {
            let state = self.state.lock();
            let contacts = state.contacts.get(&source).into_iter().flatten();
            contacts
                .map(|(identifier, contact)| Sample {
                    identifier: *identifier,
                    flags: flag::CANCELED
                        | match contact.phase {
                            Phase::Touching => flag::UP,
                            Phase::Hovering | Phase::Away => flag::UPDATE,
                        },
                    point: contact.point,
                    details: contact.details,
                })
                .collect()
        };
        if !left.is_empty() {
            let _ = self.follow(session, source, Tool::Touch, &left);
        }
    }

    pub(crate) fn follow(
        &self,
        session: &Session,
        source: Source,
        tool: Tool,
        samples: &[Sample],
    ) -> Result<(), Senseless> {
        let dots = dots(session);
        let mut told: Vec<(u32, u32, u32)> = Vec::new();
        let mut frame = Frame::default();
        {
            let mut state = self.state.lock();
            let known = state.contacts.remove(&source).unwrap_or_default();
            let followed = follow_all(session, &mut state, &known, source, samples);
            let (contacts, steps) = match followed {
                Ok(followed) => followed,
                Err(refusal) => {
                    state.contacts.insert(source, known);
                    return Err(refusal);
                }
            };
            state.last_frame = state.last_frame.wrapping_add(1);
            let number = state.last_frame;
            let first = contacts.values().map(|contact| contact.pointer).min();
            for (sample, contact, contact_steps) in steps {
                let is_first = Some(contact.pointer) == first;
                let mut flags = sample.flags | flag::CONFIDENCE;
                if is_first {
                    flags |= flag::PRIMARY;
                }
                if contact_steps.contains(&Step::Enter) {
                    flags |= flag::NEW;
                }
                if contact.phase == Phase::Touching {
                    flags |= flag::FIRST_BUTTON;
                }
                let measured = Point {
                    x: himetric(sample.point.x, dots),
                    y: himetric(sample.point.y, dots),
                };
                let pointer = PointerInfo {
                    kind: tool as u32,
                    identifier: contact.pointer,
                    frame: number,
                    flags,
                    device: source.device(),
                    window: contact.window.into(),
                    point: sample.point,
                    himetric: measured,
                    raw_point: sample.point,
                    raw_himetric: measured,
                    time: milliseconds(),
                    history: 1,
                    counter: performance_counter() as u64,
                    change: button_change(flags),
                    ..PointerInfo::default()
                };
                frame.pointers.push(ToolInfo {
                    pointer,
                    details: sample.details,
                });
                for step in contact_steps {
                    let number = match step {
                        Step::Enter => WM_POINTERENTER,
                        Step::Down => WM_POINTERDOWN,
                        Step::Update => WM_POINTERUPDATE,
                        Step::Up => WM_POINTERUP,
                        Step::Leave => WM_POINTERLEAVE,
                    };
                    told.push((contact.window, number, contact.pointer));
                }
            }
            let staying = contacts
                .into_iter()
                .filter(|(_, contact)| contact.phase != Phase::Away);
            state.contacts.insert(source, staying.collect());
        }
        tell(session, Arc::new(frame), told);
        Ok(())
    }
}

type Steps = Vec<(Sample, Contact, &'static [Step])>;

fn follow_all(
    session: &Session,
    state: &mut State,
    known: &BTreeMap<u32, Contact>,
    source: Source,
    samples: &[Sample],
) -> Result<(BTreeMap<u32, Contact>, Steps), Senseless> {
    let mut contacts = known.clone();
    let mut steps = Vec::new();
    let is_left_out = |identifier: &u32| {
        let mut given = samples.iter();
        given.all(|sample| sample.identifier != *identifier)
    };
    let mut touching = known.iter();
    let forgets = touching
        .any(|(identifier, contact)| contact.phase == Phase::Touching && is_left_out(identifier));
    if forgets && matches!(source, Source::Program(_)) {
        return Err(Senseless);
    }
    for sample in samples {
        let before = contacts.get(&sample.identifier).copied();
        let phase = before.map_or(Phase::Away, |contact| contact.phase);
        let (phase, contact_steps) = phase.follow(sample.flags).ok_or(Senseless)?;
        let under = || match source {
            Source::Screen(surface) => {
                let windows = session.windows.lock();
                windows
                    .window_at(surface, sample.point, &[])
                    .or(Some(surface))
            }
            Source::Program(_) => session.windows.lock().under(sample.point),
        };
        let window = match before {
            Some(contact) if !contact_steps.contains(&Step::Down) => contact.window,
            _ => under().unwrap_or(session.root()),
        };
        let pointer = before.map(|contact| contact.pointer).unwrap_or_else(|| {
            const FIRST: u16 = 2;
            state.last_pointer = state.last_pointer.wrapping_add(1).max(FIRST);
            state.last_pointer.into()
        });
        let contact = Contact {
            pointer,
            phase,
            window,
            point: sample.point,
            details: sample.details,
        };
        contacts.insert(sample.identifier, contact);
        steps.push((*sample, contact, contact_steps));
    }
    Ok((contacts, steps))
}

fn tell(session: &Session, frame: Arc<Frame>, told: Vec<(u32, u32, u32)>) {
    let mut touched = Vec::new();
    for (window, number, identifier) in told {
        let wants_touch = {
            let windows = session.windows.lock();
            let window = windows.get(window);
            window.is_some_and(|window| window.touch.is_some())
        };
        let told = |number| {
            Input::Contact(Box::new(Told {
                window,
                number,
                identifier,
                frames: VecDeque::from([frame.clone()]),
            }))
        };
        if !wants_touch {
            deliver(session, window, told(number));
        } else if !touched.contains(&window)
            && matches!(number, WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP)
        {
            touched.push(window);
            deliver(session, window, told(WM_TOUCH));
        }
    }
}

fn touches(frame: &Frame, window: u32) -> Vec<Touch> {
    const HUNDREDTHS: i32 = 100;
    const HAS_AREA: u32 = 4;
    let mut pointers = frame.pointers.clone();
    pointers.retain(|info| info.pointer.window == u64::from(window));
    pointers
        .iter()
        .map(|info| {
            let [marks, mask, left, top, right, bottom, ..] = info.details.0;
            let is_pen = info.pointer.kind == Tool::Pen as u32;
            let has_area = !is_pen && mask & 1 != 0 && marks == 0;
            let side = |first: u32, last: u32| {
                let len = (last as i32).saturating_sub(first as i32);
                len.max(0).saturating_mul(HUNDREDTHS) as u32
            };
            Touch {
                x: info.pointer.point.x * HUNDREDTHS,
                y: info.pointer.point.y * HUNDREDTHS,
                device: info.pointer.device,
                identifier: info.pointer.identifier,
                marks: touch_marks(info.pointer.flags, is_pen),
                mask: if has_area { HAS_AREA } else { 0 },
                time: info.pointer.time,
                extra: 0,
                size: if has_area {
                    [side(left, right), side(top, bottom)]
                } else {
                    [0; 2]
                },
            }
        })
        .collect()
}

#[derive(Debug, Default)]
pub(crate) struct Heard {
    pointers: HashMap<u32, VecDeque<Arc<Frame>>>,
    touches: VecDeque<(u64, Vec<Touch>)>,
    last_touch: u64,
    mouse: Option<Message>,
}

impl Heard {
    pub(crate) fn frames(&self, identifier: u32) -> Option<&VecDeque<Arc<Frame>>> {
        self.pointers.get(&identifier)
    }

    pub(crate) fn touches(&self, handle: u64) -> Option<&[Touch]> {
        let mut kept = self.touches.iter();
        let found = kept.find(|(known, _)| *known == handle);
        found.map(|(_, touches)| touches.as_slice())
    }

    fn keep(&mut self, touches: Vec<Touch>) -> u64 {
        const MOST: usize = 64;
        self.touches.truncate(MOST - 1);
        self.last_touch += 1;
        self.touches.push_front((self.last_touch, touches));
        self.last_touch
    }
}

static MOUSE_AS_POINTER: OnceLock<bool> = OnceLock::new();

pub(crate) fn decide_mouse(is_pointer: bool) -> bool {
    *MOUSE_AS_POINTER.get_or_init(|| is_pointer) == is_pointer
}

pub(crate) fn is_mouse_pointer() -> bool {
    MOUSE_AS_POINTER.get().copied().unwrap_or_default()
}

static WINDOWS_WITH_POINTER: Mutex<Vec<u32>> = Mutex::new(Vec::new());

thread_local! {
    static IS_WANTED_HERE: Cell<bool> = const { Cell::new(false) };
}

pub(crate) fn choose_for_window(window: u32, is_wanted: bool) {
    let _private = Private::enter();
    let mut windows = WINDOWS_WITH_POINTER.lock();
    windows.retain(|known| *known != window);
    if is_wanted {
        windows.push(window);
    }
}

pub(crate) fn choose_for_thread() {
    IS_WANTED_HERE.set(true);
}

pub(crate) fn is_pointer_for(window: u32) -> bool {
    is_mouse_pointer() || IS_WANTED_HERE.get() || WINDOWS_WITH_POINTER.lock().contains(&window)
}

pub(crate) const MOUSE_POINTER: u32 = 1;

pub(crate) struct MouseSaid {
    message: Message,
    number: u32,
    flags: u32,
    change: u32,
    is_wheel: bool,
    extra: u64,
    keys: u32,
}

impl MouseSaid {
    pub(crate) fn of(message: Message) -> Option<Self> {
        const WM_POINTERWHEEL: u32 = 0x024e;
        const WM_POINTERHWHEEL: u32 = 0x024f;
        const FIFTH_BUTTON: u64 = 2;
        let extra = message.wide >> 16 & 0xffff;
        let keys = message.wide as u32 & 0xffff;
        let is_wheel = matches!(message.number, WM_MOUSEWHEEL | WM_MOUSEHWHEEL);
        let told = if is_wheel {
            mouse_step(WM_MOUSEMOVE, keys, false)?
        } else {
            mouse_step(message.number, keys, extra == FIFTH_BUTTON)?
        };
        let number = match (message.number, told.step) {
            (WM_MOUSEWHEEL, _) => WM_POINTERWHEEL,
            (WM_MOUSEHWHEEL, _) => WM_POINTERHWHEEL,
            (_, Step::Down) => WM_POINTERDOWN,
            (_, Step::Up) => WM_POINTERUP,
            _ => WM_POINTERUPDATE,
        };
        Some(Self {
            message,
            number,
            flags: told.flags,
            change: told.change,
            is_wheel,
            extra,
            keys,
        })
    }

    pub(crate) fn as_pointer(&self) -> Message {
        let upper = if self.is_wheel {
            self.extra
        } else {
            u64::from(self.flags & 0xffff)
        };
        Message {
            number: self.number,
            wide: u64::from(MOUSE_POINTER) | upper << 16,
            long: packed(self.message.point),
            ..self.message
        }
    }

    pub(crate) fn note(&self, session: &Session, thread: &ThreadState) {
        const MOUSE: u32 = 4;
        let message = self.message;
        let dots = dots(session);
        let measured = Point {
            x: himetric(message.point.x, dots),
            y: himetric(message.point.y, dots),
        };
        let mut heard = thread.heard.lock();
        let before = heard.frames(MOUSE_POINTER).and_then(VecDeque::front);
        let before = before.and_then(|frame| frame.pointers.first());
        let pointer = PointerInfo {
            kind: MOUSE,
            identifier: MOUSE_POINTER,
            frame: before.map_or(1, |info| info.pointer.frame.wrapping_add(1)),
            flags: self.flags,
            device: MOUSE_HANDLE,
            window: message.window,
            point: message.point,
            himetric: measured,
            raw_point: message.point,
            raw_himetric: measured,
            time: message.time,
            history: 1,
            data: if self.is_wheel {
                (self.extra as i16).into()
            } else {
                0
            },
            keys: self.keys & 0x0c,
            counter: performance_counter() as u64,
            change: self.change,
            ..PointerInfo::default()
        };
        let details = Details::default();
        let frame = Frame {
            pointers: vec![ToolInfo { pointer, details }],
        };
        let frames = VecDeque::from([Arc::new(frame)]);
        heard.pointers.insert(MOUSE_POINTER, frames);
        heard.mouse = Some(message);
    }
}

pub(crate) fn promote(session: &Session, thread: &ThreadState, pointer: u32, kind: u32) -> bool {
    const TAP: u32 = 2;
    const SECOND_BUTTON: u32 = 2;

    if pointer == MOUSE_POINTER {
        let Some(message) = thread.heard.lock().mouse.take() else {
            return false;
        };
        thread.queue.post(message);
        return true;
    }
    let info = {
        let heard = thread.heard.lock();
        let frame = heard.frames(pointer).and_then(VecDeque::front).cloned();
        frame.and_then(|frame| {
            let mut pointers = frame.pointers.iter();
            pointers
                .find(|info| info.pointer.identifier == pointer)
                .copied()
        })
    };
    let Some(info) = info else {
        return false;
    };
    let flags = info.pointer.flags;
    if flags & flag::PRIMARY == 0 {
        return true;
    }
    let button = if kind & 0xffff == SECOND_BUTTON {
        Button::Right
    } else {
        Button::Left
    };
    let window = info.pointer.window as u32;
    session
        .input
        .place_over(session, window, info.pointer.point);
    if kind >> 16 == TAP {
        for is_pressed in [true, false] {
            low_level::enter(session, Action::Button { button, is_pressed }, false);
        }
    } else if flags & (flag::DOWN | flag::UP) != 0 {
        let is_pressed = flags & flag::DOWN != 0;
        low_level::enter(session, Action::Button { button, is_pressed }, false);
    }
    true
}

impl Told {
    pub(crate) fn is_of(&self, frame: u32) -> bool {
        let own = self.frames.front().and_then(|frame| frame.pointers.first());
        own.is_some_and(|info| info.pointer.frame == frame)
    }

    pub(crate) fn is_update(&self) -> bool {
        self.number == WM_POINTERUPDATE
    }

    pub(crate) fn as_mouse(&self) -> Option<(u32, Point)> {
        let number = match self.number {
            WM_POINTERDOWN => WM_LBUTTONDOWN,
            WM_POINTERUP => WM_LBUTTONDOWN + 1,
            WM_POINTERUPDATE => WM_MOUSEMOVE,
            _ => return None,
        };
        let mut pointers = self.frames.front()?.pointers.iter();
        let info = pointers.find(|info| info.pointer.identifier == self.identifier)?;
        let is_first = info.pointer.flags & flag::PRIMARY != 0;
        is_first.then_some((number, info.pointer.point))
    }

    pub(crate) fn succeed(&mut self, before: &Self) -> bool {
        const MOST: usize = 128;
        let is_same = self.is_update()
            && before.is_update()
            && (self.window, self.identifier) == (before.window, before.identifier);
        if is_same {
            self.frames.extend(before.frames.iter().cloned());
            self.frames.truncate(MOST);
        }
        is_same
    }

    pub(crate) fn message(
        &self,
        session: &Session,
        thread: &ThreadState,
        offer: &Offer,
    ) -> Option<Message> {
        let verdict = offer.weigh(&Message::new(self.window, self.number, 0, 0));
        if verdict == Verdict::Left {
            return None;
        }
        let removes = verdict == Verdict::Taken;
        let frame = self.frames.front()?;
        let mut pointers = frame.pointers.iter();
        let info = pointers.find(|info| info.pointer.identifier == self.identifier)?;
        let point = info.pointer.point;
        if self.number == WM_POINTERDOWN && removes {
            self.activate(session);
        }
        let mut heard = thread.heard.lock();
        let (wide, long) = if self.number == WM_TOUCH {
            let touches = touches(frame, self.window);
            let count = touches.len() as u64;
            let handle = if removes { heard.keep(touches) } else { 0 };
            (count, handle)
        } else {
            let flags = u64::from(info.pointer.flags & 0xffff);
            (u64::from(self.identifier) | flags << 16, packed(point))
        };
        heard.pointers.insert(self.identifier, self.frames.clone());
        if self.number == WM_POINTERLEAVE && removes {
            const MOST: usize = 32;
            if heard.pointers.len() > MOST {
                let own = self.identifier;
                heard.pointers.retain(|known, _| *known == own);
            }
        }
        let mut message = Message::new(self.window, self.number, wide, long);
        message.point = point;
        Some(message)
    }

    fn activate(&self, session: &Session) {
        const NO_ACTIVATE: u64 = 3;
        const HIT_CLIENT: u64 = 1;
        let top = session.windows.lock().top_level(self.window);
        if session.windows.lock().attention().active == top {
            return;
        }
        let wide = u64::from(self.identifier) | HIT_CLIENT << 16;
        let answer = call_window(session, self.window, WM_POINTERACTIVATE, wide, top.into());
        if answer != NO_ACTIVATE {
            activation::activate(session, top, true);
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Fingers {
    device: Option<WlTouch>,
    surfaces: HashMap<i32, (u32, Point)>,
    samples: Vec<(u32, Sample)>,
}

impl Fingers {
    pub(crate) fn follow(&mut self, seat: &WlSeat) {
        if self.device.is_none() {
            self.device = Some(seat.get_touch());
            let _shared = Private::leave();
            if let Ok(session) = Session::current() {
                session.contacts.note_screen(session);
            }
        }
    }

    pub(crate) fn told(&mut self, event: wl_touch::Event, pixel: impl Fn(u32, f64, f64) -> Point) {
        const PRESSED: u32 = flag::DOWN | flag::IN_RANGE | flag::IN_CONTACT;
        const DRAGGED: u32 = flag::UPDATE | flag::IN_RANGE | flag::IN_CONTACT;
        match event {
            wl_touch::Event::Down {
                surface, id, x, y, ..
            } => {
                let window = surface.key::<u32>().unwrap_or_default();
                let at = pixel(window, x, y);
                self.surfaces.insert(id, (window, at));
                self.add(window, id, PRESSED, at);
            }
            wl_touch::Event::Motion { id, x, y, .. } => {
                if let Some((window, at)) = self.surfaces.get_mut(&id) {
                    *at = pixel(*window, x, y);
                    let (window, at) = (*window, *at);
                    self.add(window, id, DRAGGED, at);
                }
            }
            wl_touch::Event::Up { id, .. } => {
                if let Some((window, at)) = self.surfaces.remove(&id) {
                    self.add(window, id, flag::UP, at);
                }
            }
            wl_touch::Event::Frame => self.finish(),
            wl_touch::Event::Cancel => self.cancel(),
            _ => {}
        }
    }

    fn add(&mut self, surface: u32, finger: i32, flags: u32, at: Point) {
        let sample = Sample {
            identifier: finger as u32,
            flags,
            point: at,
            details: Details::default(),
        };
        let known = self.samples.iter_mut().find(|(window, known)| {
            *window == surface && known.identifier == sample.identifier && known.flags == flags
        });
        match known {
            Some((_, known)) => *known = sample,
            None => self.samples.push((surface, sample)),
        }
    }

    fn finish(&mut self) {
        let _shared = Private::leave();
        let Ok(session) = Session::current() else {
            return;
        };
        let mut samples = std::mem::take(&mut self.samples);
        while let Some((surface, _)) = samples.first().copied() {
            let Some(origin) = session.windows.lock().shown_origin(surface) else {
                samples.retain(|(at, _)| *at != surface);
                continue;
            };
            let mut together: Vec<Sample> = Vec::new();
            let mut later = Vec::new();
            for (at, mut sample) in samples {
                let mut taken = together.iter();
                let is_taken = taken.any(|known| known.identifier == sample.identifier);
                if at != surface || is_taken {
                    later.push((at, sample));
                    continue;
                }
                sample.point.x += origin.x;
                sample.point.y += origin.y;
                let area = area_around(sample.point);
                sample.details = Details::of_area(area);
                together.push(sample);
            }
            samples = later;
            let source = Source::Screen(surface);
            let done = session
                .contacts
                .follow(session, source, Tool::Touch, &together);
            if done.is_err() {
                session.contacts.cancel(session, source);
            }
        }
    }

    fn cancel(&mut self) {
        let _shared = Private::leave();
        let surfaces = std::mem::take(&mut self.surfaces);
        self.samples.clear();
        if let Ok(session) = Session::current() {
            for (surface, _) in surfaces.into_values() {
                session.contacts.cancel(session, Source::Screen(surface));
            }
        }
    }
}

fn area_around(point: Point) -> Rect {
    const REACH: i32 = 2;
    Rect::new(
        point.x - REACH,
        point.y - REACH,
        point.x + REACH,
        point.y + REACH,
    )
}
