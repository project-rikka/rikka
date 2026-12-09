use rikka_types::Key;
use rikka_ui::MaterialSymbol;
use rikka_virtual_input::Cap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Press {
    Types(Cap),
    Holds(Modifier),
    Locks,
    Hides,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Modifier {
    Shift,
    Control,
    Alt,
    Logo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Face {
    Word(&'static str),
    Symbol(MaterialSymbol),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Slot {
    pub(crate) press: Press,
    pub(crate) face: Option<Face>,
    pub(super) units: f32,
}

impl Slot {
    pub(crate) fn is_typing(self) -> bool {
        matches!(
            self.press,
            Press::Types(Cap::Levels(..) | Cap::Named(Key::Space))
        )
    }
}

const fn slot(press: Press, face: Face, units: f32) -> Slot {
    Slot {
        press,
        face: Some(face),
        units,
    }
}

const fn character(plain: char, shifted: char) -> Slot {
    wide_character(plain, shifted, 1.0)
}

const fn wide_character(plain: char, shifted: char, units: f32) -> Slot {
    Slot {
        press: Press::Types(Cap::Levels(plain, shifted)),
        face: None,
        units,
    }
}

const fn named(key: Key, face: Face, units: f32) -> Slot {
    slot(Press::Types(Cap::Named(key)), face, units)
}

const fn word(key: Key, word: &'static str) -> Slot {
    named(key, Face::Word(word), 1.0)
}

const fn symbol(key: Key, symbol: MaterialSymbol) -> Slot {
    named(key, Face::Symbol(symbol), 1.0)
}

const fn modifier_key(modifier: Modifier, word: &'static str, units: f32) -> Slot {
    slot(Press::Holds(modifier), Face::Word(word), units)
}

pub(crate) const ROWS: &[&[Slot]] = &[
    &[
        word(Key::Escape, "Esc"),
        word(Key::F(1), "F1"),
        word(Key::F(2), "F2"),
        word(Key::F(3), "F3"),
        word(Key::F(4), "F4"),
        word(Key::F(5), "F5"),
        word(Key::F(6), "F6"),
        word(Key::F(7), "F7"),
        word(Key::F(8), "F8"),
        word(Key::F(9), "F9"),
        word(Key::F(10), "F10"),
        word(Key::F(11), "F11"),
        word(Key::F(12), "F12"),
        word(Key::PrintScreen, "PrtSc"),
        word(Key::Delete, "Del"),
        slot(
            Press::Hides,
            Face::Symbol(MaterialSymbol::KEYBOARD_HIDE),
            1.0,
        ),
    ],
    &[
        character('`', '~'),
        character('1', '!'),
        character('2', '@'),
        character('3', '#'),
        character('4', '$'),
        character('5', '%'),
        character('6', '^'),
        character('7', '&'),
        character('8', '*'),
        character('9', '('),
        character('0', ')'),
        character('-', '_'),
        character('=', '+'),
        named(Key::Backspace, Face::Symbol(MaterialSymbol::BACKSPACE), 2.0),
        word(Key::Home, "Home"),
    ],
    &[
        named(Key::Tab, Face::Symbol(MaterialSymbol::KEYBOARD_TAB), 1.5),
        character('q', 'Q'),
        character('w', 'W'),
        character('e', 'E'),
        character('r', 'R'),
        character('t', 'T'),
        character('y', 'Y'),
        character('u', 'U'),
        character('i', 'I'),
        character('o', 'O'),
        character('p', 'P'),
        character('[', '{'),
        character(']', '}'),
        wide_character('\\', '|', 1.5),
        word(Key::PageUp, "PgUp"),
    ],
    &[
        slot(
            Press::Locks,
            Face::Symbol(MaterialSymbol::KEYBOARD_CAPSLOCK),
            1.75,
        ),
        character('a', 'A'),
        character('s', 'S'),
        character('d', 'D'),
        character('f', 'F'),
        character('g', 'G'),
        character('h', 'H'),
        character('j', 'J'),
        character('k', 'K'),
        character('l', 'L'),
        character(';', ':'),
        character('\'', '"'),
        named(
            Key::Enter,
            Face::Symbol(MaterialSymbol::KEYBOARD_RETURN),
            2.25,
        ),
        word(Key::PageDown, "PgDn"),
    ],
    &[
        modifier_key(Modifier::Shift, "Shift", 2.25),
        character('z', 'Z'),
        character('x', 'X'),
        character('c', 'C'),
        character('v', 'V'),
        character('b', 'B'),
        character('n', 'N'),
        character('m', 'M'),
        character(',', '<'),
        character('.', '>'),
        character('/', '?'),
        modifier_key(Modifier::Shift, "Shift", 1.75),
        symbol(Key::ArrowUp, MaterialSymbol::ARROW_UPWARD),
        word(Key::End, "End"),
    ],
    &[
        modifier_key(Modifier::Control, "Ctrl", 1.25),
        modifier_key(Modifier::Logo, "Super", 1.25),
        modifier_key(Modifier::Alt, "Alt", 1.25),
        named(Key::Space, Face::Word("Space"), 6.25),
        modifier_key(Modifier::Alt, "Alt", 1.0),
        symbol(Key::Menu, MaterialSymbol::MENU),
        modifier_key(Modifier::Control, "Ctrl", 1.0),
        symbol(Key::ArrowLeft, MaterialSymbol::ARROW_BACK),
        symbol(Key::ArrowDown, MaterialSymbol::ARROW_DOWNWARD),
        symbol(Key::ArrowRight, MaterialSymbol::ARROW_FORWARD),
    ],
];

pub(crate) const UNITS: f32 = span(ROWS[0]);

const _: () = assert!(is_rectangular(ROWS), "every keyboard row must span UNITS");

const fn span(row: &[Slot]) -> f32 {
    let mut total = 0.0;
    let mut index = 0;
    while index < row.len() {
        total += row[index].units;
        index += 1;
    }
    total
}

const fn is_rectangular(rows: &[&[Slot]]) -> bool {
    let mut index = 0;
    while index < rows.len() {
        if span(rows[index]) != span(rows[0]) {
            return false;
        }
        index += 1;
    }
    true
}

pub(crate) fn caps() -> impl Iterator<Item = Cap> {
    ROWS.iter().flat_map(|row| row.iter()).filter_map(|slot| {
        let Press::Types(cap) = slot.press else {
            return None;
        };
        Some(cap)
    })
}

pub(super) fn slot_at(row: usize, index: usize) -> Option<Slot> {
    ROWS.get(row)?.get(index).copied()
}
