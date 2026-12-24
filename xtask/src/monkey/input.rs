use std::path::Path;
use std::time::Duration;

use rand::rngs::StdRng;
use rand::seq::IndexedRandom as _;
use rand::{RngExt as _, SeedableRng as _};
use rikka_virtual_input::{
    AbsolutePosition, KeyCode, PhysicalKeyboard, Pointer, PointerButton, Result, Seat, TextKeyboard,
};

const PACE: std::ops::Range<u64> = 8..70;

const REST: Duration = Duration::from_millis(700);

const DOUBLE_CLICK_GAP: Duration = Duration::from_millis(60);

const DRAG_PACE: Duration = Duration::from_millis(12);

const NEARBY: i32 = 90;

const MODIFIERS: [KeyCode; 3] = [
    KeyCode::from_evdev(29),
    KeyCode::from_evdev(42),
    KeyCode::from_evdev(56),
];

const LETTERS: [std::ops::RangeInclusive<u32>; 4] = [2..=13, 16..=27, 30..=41, 43..=53];

const COMMANDS: [u32; 14] = [
    1, 14, 15, 28, 57, 102, 103, 104, 105, 106, 107, 108, 109, 111,
];

const FUNCTIONS: [u32; 12] = [59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 87, 88];

const TEXTS: [&str; 10] = [
    "hello",
    "0",
    "-1",
    "99999999999999999999",
    "1e308",
    "日本語の文章",
    "👩‍👩‍👧‍👦🇯🇵",
    "שלום עולם",
    "e\u{301}\u{327}",
    "/../ \"'<>&%s",
];

#[derive(Clone, Copy)]
enum Deed {
    Click,
    DoubleClick,
    Menu,
    OtherClick,
    Point,
    Drag,
    Scroll,
    Letter,
    Text,
    Command,
    Function,
    Chord,
    Rest,
}

const DEEDS: [(Deed, u32); 13] = [
    (Deed::Click, 28),
    (Deed::DoubleClick, 4),
    (Deed::Menu, 7),
    (Deed::OtherClick, 2),
    (Deed::Point, 6),
    (Deed::Drag, 9),
    (Deed::Scroll, 9),
    (Deed::Letter, 8),
    (Deed::Text, 4),
    (Deed::Command, 12),
    (Deed::Function, 1),
    (Deed::Chord, 9),
    (Deed::Rest, 1),
];

pub(super) struct Extent {
    pub(super) width: u32,
    pub(super) height: u32,
}

pub(super) struct Hands {
    random: StdRng,
    screen: Extent,
    spot: (u32, u32),
    pointer: Pointer,
    keyboard: PhysicalKeyboard,
    writer: TextKeyboard,
    _seat: Seat,
}

impl Hands {
    pub(super) fn connect(socket: &Path, screen: Extent, seed: u32) -> Result<Self> {
        let seat = Seat::connect_to(socket)?;
        Ok(Self {
            random: StdRng::seed_from_u64(seed.into()),
            spot: (screen.width / 2, screen.height / 2),
            screen,
            pointer: seat.pointer()?,
            keyboard: seat.physical_keyboard()?,
            writer: seat.text_keyboard()?,
            _seat: seat,
        })
    }

    pub(super) fn act(&mut self) -> Result<Duration> {
        let (deed, _) = *DEEDS
            .choose_weighted(&mut self.random, |(_, weight)| *weight)
            .expect("every deed has a weight");
        match deed {
            Deed::Click => self.click(PointerButton::Primary)?,
            Deed::DoubleClick => {
                self.click(PointerButton::Primary)?;
                std::thread::sleep(DOUBLE_CLICK_GAP);
                self.strike(PointerButton::Primary)?;
            }
            Deed::Menu => self.click(PointerButton::Secondary)?,
            Deed::OtherClick => {
                let buttons = [
                    PointerButton::Middle,
                    PointerButton::Back,
                    PointerButton::Forward,
                ];
                let button = self.one_of(&buttons);
                self.click(button)?;
            }
            Deed::Point => self.point()?,
            Deed::Drag => self.drag()?,
            Deed::Scroll => {
                let distance = self.random.random_range(-6..=6) * 120;
                match self.random.random_bool(0.2) {
                    true => self.pointer.scroll_value120(distance, 0)?,
                    false => self.pointer.scroll_value120(0, distance)?,
                }
            }
            Deed::Letter => {
                let key = self.letter();
                self.tap(key)?;
            }
            Deed::Text => {
                let text = self.one_of(&TEXTS);
                self.writer.type_text(text)?;
            }
            Deed::Command => {
                let key = self.one_of(&COMMANDS);
                self.tap(KeyCode::from_evdev(key))?;
            }
            Deed::Function => {
                let key = self.one_of(&FUNCTIONS);
                self.tap(KeyCode::from_evdev(key))?;
            }
            Deed::Chord => self.chord()?,
            Deed::Rest => return Ok(REST),
        }
        Ok(Duration::from_millis(self.random.random_range(PACE)))
    }

    fn click(&mut self, button: PointerButton) -> Result<()> {
        self.point()?;
        self.strike(button)
    }

    fn strike(&self, button: PointerButton) -> Result<()> {
        self.pointer.press(button)?;
        self.pointer.release(button)
    }

    fn drag(&mut self) -> Result<()> {
        self.point()?;
        self.pointer.press(PointerButton::Primary)?;
        for _ in 0..self.random.random_range(2..12) {
            self.point()?;
            std::thread::sleep(DRAG_PACE);
        }
        self.pointer.release(PointerButton::Primary)
    }

    fn point(&mut self) -> Result<()> {
        let Extent { width, height } = self.screen;
        self.spot = match self.random.random_bool(0.4) {
            true => (
                nearby(&mut self.random, self.spot.0, width),
                nearby(&mut self.random, self.spot.1, height),
            ),
            false => (
                self.random.random_range(0..width),
                self.random.random_range(0..height),
            ),
        };
        let (x, y) = self.spot;
        self.pointer
            .move_to(AbsolutePosition::new(x, y, width, height))
    }

    fn chord(&mut self) -> Result<()> {
        let held = MODIFIERS
            .into_iter()
            .filter(|_| self.random.random_bool(0.45))
            .collect::<Vec<_>>();
        let key = match self.random.random_bool(0.6) {
            true => self.letter(),
            false => KeyCode::from_evdev(self.one_of(&COMMANDS)),
        };
        for modifier in &held {
            self.keyboard.press(*modifier)?;
        }
        self.tap(key)?;
        for modifier in held.iter().rev() {
            self.keyboard.release(*modifier)?;
        }
        Ok(())
    }

    fn tap(&self, key: KeyCode) -> Result<()> {
        self.keyboard.press(key)?;
        self.keyboard.release(key)
    }

    fn letter(&mut self) -> KeyCode {
        let row = self.random.random_range(0..LETTERS.len());
        KeyCode::from_evdev(self.random.random_range(LETTERS[row].clone()))
    }

    fn one_of<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.random.random_range(0..items.len())]
    }
}

fn nearby(random: &mut StdRng, from: u32, end: u32) -> u32 {
    from.saturating_add_signed(random.random_range(-NEARBY..=NEARBY))
        .min(end - 1)
}
