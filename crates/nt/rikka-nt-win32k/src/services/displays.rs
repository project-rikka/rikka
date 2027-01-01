use rikka_nt_abi::{Guid, NtStatus};
use rikka_nt_graphics::{AdapterDescription, ColorSpace, Light};
use rikka_nt_kernel::subsystem::{Card, DONE, Reply, User, device_interfaces, set_last_error};

use super::session;
use crate::display::{DEPTHS, FULL_DEPTH};
use crate::metrics::{MILLIHERTZ, Screen};
use crate::session::Session;

const SOURCE_NAME: &str = "\\\\.\\DISPLAY1";
const MONITOR_NAME: &str = "Generic PnP Monitor";
const MONITORS: Guid = Guid::new("e6f07b5f-ee97-4a90-b076-33f57bf4eaa7");
const ADAPTERS: Guid = Guid::new("5b45201d-f2f2-4f3b-85bb-30ff1f953599");
const CLASS_OF_ADAPTERS: &str = "4d36e968-e325-11ce-bfc1-08002be10318";
const CLASS_OF_MONITORS: &str = "4d36e96e-e325-11ce-bfc1-08002be10318";
const DISPLAY_PORT: u32 = 10;

struct Record(Vec<u8>);

impl Record {
    fn new(len: usize) -> Self {
        Self(vec![0; len])
    }

    fn word(&mut self, at: usize, value: u32) -> &mut Self {
        self.0[at..at + 4].copy_from_slice(&value.to_le_bytes());
        self
    }

    fn half(&mut self, at: usize, value: u16) -> &mut Self {
        self.0[at..at + 2].copy_from_slice(&value.to_le_bytes());
        self
    }

    fn long(&mut self, at: usize, value: u64) -> &mut Self {
        self.0[at..at + 8].copy_from_slice(&value.to_le_bytes());
        self
    }

    fn text(&mut self, at: usize, text: &str) -> &mut Self {
        for (index, unit) in text.encode_utf16().enumerate() {
            self.half(at + index * 2, unit);
        }
        self
    }

    fn write(&self, to: User<u8>, room: usize) -> Reply {
        to.write_all(&self.0[..room.min(self.0.len())])?;
        DONE
    }

    fn answer(&self, to: User<u8>, room: usize) -> Reply {
        const HEADER_LEN: usize = 20;
        if room < self.0.len() {
            return Err(NtStatus::INVALID_PARAMETER);
        }
        to.byte_offset(HEADER_LEN)
            .write_all(&self.0[HEADER_LEN..])?;
        DONE
    }
}

fn first_interface(class: Guid) -> String {
    let all = device_interfaces(class).into_iter();
    { all }.next().unwrap_or_default()
}

pub(super) fn display_device(device: u64, index: u32, to: User<u8>, flags: u32) -> Reply {
    const WANTS_INTERFACE: u32 = 1;
    const NAME_AT: usize = 328;
    const KEY_AT: usize = 584;
    const CLASS_KEYS: &str = "\\Registry\\Machine\\System\\CurrentControlSet\\Control\\Class";
    const LEN: usize = 840;
    const IS_ACTIVE: u32 = 0x1;
    const IS_PRIMARY: u32 = 0x4;
    if index != 0 {
        return Err(NtStatus::UNSUCCESSFUL);
    }
    let mut record = Record::new(LEN);
    record.word(0, LEN as u32);
    if device == 0 {
        let adapter = AdapterDescription::current();
        record
            .text(4, SOURCE_NAME)
            .text(68, adapter.as_ref().map_or("", |adapter| &adapter.name))
            .word(324, IS_ACTIVE | IS_PRIMARY)
            .text(
                KEY_AT,
                &format!("{CLASS_KEYS}\\{{{CLASS_OF_ADAPTERS}}}\\0000"),
            );
        if let Some(card) = Card::all().first() {
            record.text(NAME_AT, &card.short_id());
        }
    } else {
        let path = first_interface(MONITORS);
        record
            .text(4, &format!("{SOURCE_NAME}\\Monitor0"))
            .text(68, MONITOR_NAME)
            .word(324, IS_ACTIVE);
        if flags & WANTS_INTERFACE != 0 {
            record.text(NAME_AT, &path);
        } else {
            record.text(
                NAME_AT,
                &format!("MONITOR\\Default_Monitor\\{{{CLASS_OF_MONITORS}}}\\0000"),
            );
        }
    }
    let room = to.cast::<u32>().read()? as usize;
    record.write(to, room)
}

pub(super) fn modes(screen: Screen) -> Vec<Screen> {
    const SIZES: [(i32, i32); 25] = [
        (320, 200),
        (320, 240),
        (400, 300),
        (512, 384),
        (640, 400),
        (640, 480),
        (720, 480),
        (800, 600),
        (1024, 768),
        (1152, 864),
        (1280, 720),
        (1280, 768),
        (1280, 800),
        (1280, 960),
        (1280, 1024),
        (1360, 768),
        (1366, 768),
        (1440, 900),
        (1600, 900),
        (1600, 1200),
        (1680, 1050),
        (1920, 1080),
        (1920, 1200),
        (2560, 1440),
        (3840, 2160),
    ];
    const USUAL_REFRESH: u32 = 60 * MILLIHERTZ;
    let is_smaller = |&(width, height): &(i32, i32)| {
        width <= screen.width
            && height <= screen.height
            && (width, height) != (screen.width, screen.height)
    };
    let own = (screen.width, screen.height);
    let sizes = SIZES.into_iter().filter(is_smaller).chain([own]);
    let rates = if screen.hertz() > USUAL_REFRESH / MILLIHERTZ {
        vec![USUAL_REFRESH, screen.refresh]
    } else {
        vec![screen.refresh]
    };
    sizes
        .flat_map(|(width, height)| {
            rates.iter().map(move |&refresh| Screen {
                width,
                height,
                refresh,
            })
        })
        .collect()
}

pub(super) fn redirection(_window: u64, _index: u32, _to: User<u8>, _len: User<u32>) -> u32 {
    const NO: u32 = 0;
    const NO_DEVICE_BITMAP: u32 = 1;
    set_last_error(NO_DEVICE_BITMAP);
    NO
}

pub(super) fn occlusion(request: User<u64>) -> Reply {
    let window = request.read()?;
    let session = Session::current()?;
    let windows = session.windows.lock();
    match windows.resolve(window as u32) {
        Some(window) if windows.is_visible(window) => DONE,
        _ => Err(NtStatus::GRAPHICS_PRESENT_OCCLUDED),
    }
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(super) struct ModeList {
    adapter: u32,
    source: u32,
    modes: u64,
    count: u32,
    end: u32,
}

unsafe impl rikka_nt_abi::Plain for ModeList {}

type Mode = [u32; 11];

pub(super) fn display_modes(request: User<ModeList>) -> Reply {
    const FORMATS: [u32; 5] = [22, 23, 32, 31, 113];
    const PROGRESSIVE: u32 = 1;
    const UPRIGHT: u32 = 1;
    const SUITS_MONITOR: u32 = 1;
    const IS_PHYSICAL: u32 = 1 << 7;
    let mut asked = request.read()?;
    let screen = Session::current()?.display.own_screen();
    let modes: Vec<Mode> = modes(screen)
        .into_iter()
        .flat_map(|mode| {
            FORMATS.map(|format| {
                [
                    mode.width as u32,
                    mode.height as u32,
                    format,
                    mode.hertz(),
                    mode.refresh,
                    MILLIHERTZ,
                    PROGRESSIVE,
                    UPRIGHT,
                    0,
                    SUITS_MONITOR,
                    IS_PHYSICAL,
                ]
            })
        })
        .collect();
    let room = asked.count as usize;
    asked.count = modes.len() as u32;
    request.write(asked)?;
    if let Some(to) = User::<Mode>::new(asked.modes).given() {
        if room < modes.len() {
            return Err(NtStatus::BUFFER_TOO_SMALL);
        }
        to.write_all(&modes)?;
    }
    DONE
}

pub(super) fn display_settings(_device: u64, mode: u32, to: User<u8>, _flags: u32) -> Reply {
    const LEN: usize = 220;
    const CURRENT: u32 = u32::MAX;
    const REGISTRY: u32 = u32::MAX - 1;
    const VERSION: u16 = 0x0401;
    const FIELDS: u32 = 0x2000_0000 | 0x0020 | 0x0080 | 0x007c_0000;
    const DRIVER: &str = "cdd";
    let display = &Session::current()?.display;
    let (chosen, depth) = match mode {
        CURRENT => (display.screen(), display.depth()),
        REGISTRY => (display.own_screen(), FULL_DEPTH),
        index => {
            let index = index as usize;
            let screen = *modes(display.own_screen())
                .get(index / DEPTHS.len())
                .ok_or(NtStatus::INVALID_PARAMETER_2)?;
            (screen, DEPTHS[index % DEPTHS.len()])
        }
    };
    let mut record = Record::new(LEN);
    record
        .text(0, DRIVER)
        .half(64, VERSION)
        .half(66, VERSION)
        .half(68, LEN as u16)
        .word(72, FIELDS)
        .half(166, 96)
        .word(168, depth)
        .word(172, chosen.width as u32)
        .word(176, chosen.height as u32)
        .word(184, chosen.hertz());
    record.write(to, LEN)
}

pub(super) fn device_information(packet: User<u8>) -> Reply {
    const SOURCE: u32 = 1;
    const TARGET: u32 = 2;
    const PREFERRED_MODE: u32 = 3;
    const ADAPTER: u32 = 4;
    const ADVANCED_COLOR: u32 = 9;
    const WHITE_LEVEL: u32 = 11;
    const ADVANCED_COLOR_MODE: u32 = 15;
    const EVERYTHING: [u32; 2] = [-21_i32 as u32, -2_i32 as u32];
    const SOURCE_NUMBER: u32 = -14_i32 as u32;
    const SOURCE_STATE: u32 = -13_i32 as u32;
    const DISPLAY_SWITCH: u32 = -34_i32 as u32;
    let [kind, room] = packet.cast::<[u32; 2]>().read()?;
    let display = &Session::current()?.display;
    let (screen, light) = (display.screen(), display.light());
    let record = match kind {
        SOURCE => {
            let mut record = Record::new(84);
            record.text(20, SOURCE_NAME);
            record
        }
        TARGET => {
            const HAS_NAME: u32 = 1;
            let mut record = Record::new(420);
            record
                .word(20, HAS_NAME)
                .word(24, DISPLAY_PORT)
                .text(36, MONITOR_NAME)
                .text(164, &first_interface(MONITORS));
            record
        }
        PREFERRED_MODE => {
            let mut record = Record::new(80);
            record
                .word(20, screen.width as u32)
                .word(24, screen.height as u32);
            put_signal(&mut record, 32, screen);
            record
        }
        ADAPTER => {
            let mut record = Record::new(276);
            record.text(20, &first_interface(ADAPTERS));
            record
        }
        ADVANCED_COLOR => {
            const IS_THERE: u32 = 1;
            const IS_ON: u32 = 1 << 1;
            let mut record = Record::new(32);
            if light.is_high {
                record.word(20, IS_THERE | IS_ON);
            }
            record.word(28, depth(&light));
            record
        }
        ADVANCED_COLOR_MODE => {
            const IS_THERE: u32 = 1;
            const IS_ON: u32 = 1 << 1;
            const TAKES_HDR: u32 = 1 << 4;
            const WANTS_HDR: u32 = 1 << 5;
            const HDR: u32 = 2;
            let mut record = Record::new(36);
            if light.is_high {
                record
                    .word(20, IS_THERE | IS_ON | TAKES_HDR | WANTS_HDR)
                    .word(32, HDR);
            }
            record.word(28, depth(&light));
            record
        }
        WHITE_LEVEL => {
            const USUAL: (f32, f32) = (80.0, 1000.0);
            let mut record = Record::new(24);
            record.word(20, (light.white / USUAL.0 * USUAL.1).round() as u32);
            record
        }
        SOURCE_NUMBER => {
            const LEN: usize = 0x28;
            const ASKS_FOR_ADAPTER: u32 = 1;
            const NUMBER: u32 = 0x0001_0001;
            let how = packet.byte_offset(0x24).cast::<u32>().read()?;
            let [low, high] = AdapterDescription::IDENTIFIER;
            let mut record = Record::new(LEN);
            record.word(0x14, NUMBER).word(0x24, how);
            if how & ASKS_FOR_ADAPTER != 0 {
                let asked = packet.byte_offset(0x14).cast::<u32>().read()?;
                if asked != NUMBER {
                    return Err(NtStatus::NOT_FOUND);
                }
                let found = packet.byte_offset(8).cast::<[u32; 3]>();
                found.write([low, high, 0])?;
            }
            record
        }
        DISPLAY_SWITCH => Record::new(0x308),
        SOURCE_STATE => Record::new(0x24),
        kind if EVERYTHING.contains(&kind) => {
            let [low, high, source] = packet.byte_offset(8).cast::<[u32; 3]>().read()?;
            let adapter = AdapterDescription::of([low, high]).ok_or(NtStatus::NOT_FOUND)?;
            everything(&adapter, (screen, light), source)
        }
        kind => {
            tracing::warn!(kind = kind.cast_signed(), "unknown question about display");
            return Err(NtStatus::INVALID_PARAMETER);
        }
    };
    record.answer(packet, room as usize)
}

fn put_signal(record: &mut Record, at: usize, screen: Screen) {
    const PROGRESSIVE: u32 = 1;
    let (width, height) = (screen.width as u32, screen.height as u32);
    let pixels = u64::from(width) * u64::from(height);
    record
        .long(
            at,
            pixels * u64::from(screen.refresh) / u64::from(MILLIHERTZ),
        )
        .word(at + 8, screen.refresh * height)
        .word(at + 12, MILLIHERTZ)
        .word(at + 16, screen.refresh)
        .word(at + 20, MILLIHERTZ)
        .word(at + 24, width)
        .word(at + 28, height)
        .word(at + 32, width)
        .word(at + 36, height)
        .word(at + 44, PROGRESSIVE);
}

fn depth(light: &Light) -> u32 {
    if light.is_high { 10 } else { 8 }
}

fn everything(
    adapter: &AdapterDescription,
    (screen, light): (Screen, Light),
    source: u32,
) -> Record {
    const LEN: usize = 0x808;
    const NO_SOURCE: u32 = u32::MAX;
    const HALVES: [usize; 2] = [0x14, 0x340];
    const DESKTOP: usize = 0x66c;
    const NAME: usize = 0x67c;
    const COLOR_DEPTH: usize = 0x7b8;
    const COLOR_SPACE: usize = 0x7bc;
    const PRIMARIES: usize = 0x7c0;
    const WHOLE: f32 = (1 << 20) as f32;
    const LUMINANCE: usize = 0x7e0;
    const TEN_THOUSANDTHS: f32 = 10_000.0;
    const ON_PCI: u32 = 1;
    let card = Card::with_numbers(adapter.vendor, adapter.device);
    let [maker, subsystem, revision] = card.map_or([0; 3], |card| {
        [
            card.subsystem_vendor.into(),
            card.subsystem.into(),
            card.revision.into(),
        ]
    });
    let mut record = Record::new(LEN);
    for half in HALVES {
        record
            .word(half, ON_PCI)
            .word(half + 4, adapter.vendor)
            .word(half + 8, adapter.device)
            .word(half + 0xc, maker)
            .word(half + 0x10, subsystem)
            .word(half + 0x14, revision)
            .word(half + 0x18, adapter.driver_model)
            .text(half + 0x1c, &adapter.name);
    }
    if source != NO_SOURCE {
        record
            .word(DESKTOP + 8, screen.width as u32)
            .word(DESKTOP + 12, screen.height as u32)
            .text(NAME, SOURCE_NAME)
            .word(COLOR_DEPTH, depth(&light));
        if light.is_high {
            record.word(COLOR_SPACE, ColorSpace::HDR10);
        }
    }
    for (index, value) in light.primaries.iter().flatten().enumerate() {
        record.word(PRIMARIES + index * 4, (value * WHOLE).round() as u32);
    }
    let luminance = [light.darkest, light.brightest, light.brightest_all_over];
    for (index, value) in luminance.iter().enumerate() {
        record.word(LUMINANCE + index * 4, (value * TEN_THOUSANDTHS) as u32);
    }
    record
}

pub(super) fn path_count(_flags: u32, to: User<u32>) -> Reply {
    to.write(1)?;
    DONE
}

pub(super) fn paths(_flags: u32, count: User<u32>, to: User<u8>, topology: User<u32>) -> Reply {
    const LEN: usize = 0xd8;
    const KNOWN: u64 = 0x87 | 1 << 9 | 1 << 11 | 1 << 17 | 1 << 24 | 1 << 42;
    const IN_USE: u64 = 1 << 56 | 0b111 << 61;
    const UPRIGHT: u32 = 1;
    const UNSCALED: u32 = 1;
    const MONITOR: u32 = 0;
    const EXTERNAL: u32 = 4;
    let screen = Session::current()?.display.screen();
    let room = count.read()?;
    count.write(1)?;
    if room < 1 {
        return Err(NtStatus::BUFFER_TOO_SMALL);
    }
    let mut record = Record::new(LEN);
    record.long(0, KNOWN | IN_USE);
    let [low, high] = AdapterDescription::IDENTIFIER;
    record.word(0x10, low).word(0x14, high).word(0x1c, MONITOR);
    put_signal(&mut record, 0x20, screen);
    record
        .word(0x50, DISPLAY_PORT)
        .word(0x68, UPRIGHT)
        .word(0x6c, UNSCALED)
        .word(0x7c, screen.width as u32)
        .word(0x80, screen.height as u32)
        .word(0xc4, screen.refresh)
        .word(0xc8, MILLIHERTZ);
    record.write(to, LEN)?;
    if let Some(topology) = topology.given() {
        topology.write(EXTERNAL)?;
    }
    DONE
}

pub(super) fn refresh_matches(one: u32, other: u32) -> bool {
    one.div_ceil(MILLIHERTZ) == other.div_ceil(MILLIHERTZ)
}

pub(super) fn change_settings(
    _device: u64,
    settings: User<u8>,
    flags: u32,
    _parameter: u64,
) -> i32 {
    const DONE: i32 = 0;
    const NO_SUCH_MODE: i32 = -2;
    const FIELDS: usize = 72;
    const DEPTH: usize = 168;
    const WIDTH: usize = 172;
    const REFRESH: usize = 184;
    const HAS_DEPTH: u32 = 0x0004_0000;
    const HAS_SIZE: u32 = 0x0008_0000 | 0x0010_0000;
    const HAS_REFRESH: u32 = 0x0040_0000;
    const ONLY_TESTS: u32 = 2;
    const NOT_YET: u32 = 0x1000_0000;
    let Some(settings) = settings.given() else {
        if let Some(session) = session()
            && flags & (ONLY_TESTS | NOT_YET) == 0
        {
            session.choose_screen(None, FULL_DEPTH);
        }
        return DONE;
    };
    let word = |at: usize| settings.byte_offset(at).cast::<u32>().read();
    let (Ok(fields), Ok(width), Ok(height)) = (word(FIELDS), word(WIDTH), word(WIDTH + 4)) else {
        return NO_SUCH_MODE;
    };
    let Some(session) = session() else {
        return NO_SUCH_MODE;
    };
    let present = session.display.screen();
    let (width, height) = if fields & HAS_SIZE == 0 {
        (present.width, present.height)
    } else {
        (width as i32, height as i32)
    };
    let depth = match word(DEPTH) {
        Ok(depth) if fields & HAS_DEPTH != 0 && depth != 0 => depth,
        _ => session.display.depth(),
    };
    let refresh = match word(REFRESH) {
        Ok(refresh) if fields & HAS_REFRESH != 0 && refresh > 1 => Some(refresh),
        _ => None,
    };
    let known = modes(session.display.own_screen());
    let found = known
        .iter()
        .filter(|mode| (mode.width, mode.height) == (width, height))
        .rfind(|mode| {
            refresh.is_none_or(|refresh| refresh_matches(mode.refresh, refresh * MILLIHERTZ))
        });
    let Some(found) = found.filter(|_| DEPTHS.contains(&depth)) else {
        return NO_SUCH_MODE;
    };
    if flags & (ONLY_TESTS | NOT_YET) == 0 {
        session.choose_screen(Some(*found), depth);
    }
    DONE
}

pub(super) fn active_resolutions() -> u32 {
    1
}

pub(super) fn set_colors(count: u32, elements: User<u32>, colors: User<u32>, _flags: u32) -> bool {
    const WM_SYSCOLORCHANGE: u32 = 0x0015;
    const MOST: u32 = 64;
    let Some(session) = session() else {
        return false;
    };
    let count = count.min(MOST) as usize;
    let (Ok(elements), Ok(colors)) = (elements.read_all(count), colors.read_all(count)) else {
        return false;
    };
    for (element, color) in elements.into_iter().zip(colors) {
        session.set_system_color(element as usize, color);
    }
    let tops = session.windows.lock().top_levels();
    for top in tops {
        crate::messages::post(session, top, WM_SYSCOLORCHANGE, 0, 0);
    }
    true
}
