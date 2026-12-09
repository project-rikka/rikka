use rikka_theme::Corner;
use rikka_ui::{
    Curve, DurationToken, Element, Length, Motion, Property, Space, TextStyled, View, fade,
    is_exiting, motion, offset, palette, text,
};
use rikka_virtual_input::Cap;
use rikka_widgets::{column, column_of, container, icon, row_of, spacer};

use crate::keycap::{Tone, keycap};
use crate::keypad::Keypad;
use crate::latch::{Latch, Latches};
use crate::layout::{self, Face, Press, Slot};

const UNIT: f32 = 46.0;

const GAP: Space = Space::TIGHT;

const FUNCTION: f32 = 34.0;

const PADDING: Space = Space::NORMAL;

const SYMBOL: f32 = 20.0;

const RISE: f32 = 24.0;

const ARRIVING: Curve = Motion::enter(DurationToken::Medium4).curve(Property::Spatial);

pub(crate) const EXIT_DURATION: DurationToken = DurationToken::Short4;

pub(crate) const WIDTH: f32 = width(layout::UNITS) + PADDING.px() * 2.0;

pub(crate) const HEIGHT: f32 =
    FUNCTION + (layout::ROWS.len() - 1) as f32 * (UNIT + GAP.px()) + PADDING.px() * 2.0;

pub(crate) fn view(keypad: &Keypad) -> impl View {
    column! {
        if !is_exiting() {
            board(keypad.latches()).transition(
                (fade() + offset(0.0, RISE))
                    .enter(ARRIVING)
                    .exit(Motion::exit(EXIT_DURATION).curve(Property::Spatial)),
            );
        }
    }
}

fn board(latches: &Latches) -> impl View {
    let rows = column_of(
        layout::ROWS
            .iter()
            .enumerate()
            .map(|(number, keys)| rank(number, keys, latches)),
    )
    .gap(GAP);

    container(rows)
        .background(palette().background)
        .radius(Corner::Window)
        .glass()
        .padding(PADDING)
}

fn height(row: usize) -> f32 {
    match row {
        0 => FUNCTION,
        _ => UNIT,
    }
}

fn rank(number: usize, keys: &[Slot], latches: &Latches) -> impl View {
    let height = height(number);
    row_of(keys.iter().enumerate().map(|(place, slot)| {
        keycap(
            face(*slot, latches),
            width(slot.units),
            height,
            move |keypad: &mut Keypad| keypad.pressed(number, place),
            move |keypad: &mut Keypad| keypad.released(number, place),
        )
        .tone(tone(*slot))
        .latch(key_latch(*slot, latches))
    }))
    .gap(GAP)
}

fn tone(slot: Slot) -> Tone {
    match slot.is_typing() {
        true => Tone::Typing,
        false => Tone::Control,
    }
}

fn key_latch(slot: Slot, latches: &Latches) -> Latch {
    match slot.press {
        Press::Holds(modifier) => latches.latch(modifier),
        Press::Locks if latches.is_locked() => Latch::Locked,
        _ => Latch::Off,
    }
}

const fn width(units: f32) -> f32 {
    units * UNIT + (units - 1.0) * GAP.px()
}

fn face(slot: Slot, latches: &Latches) -> Element {
    match (slot.press, slot.face) {
        (Press::Types(Cap::Levels(plain, shifted)), _) => {
            let typed = typed(plain, shifted, latches);
            motion::swap(typed, text(typed.to_string()).heading().medium())
        }
        (_, Some(Face::Word(word))) => text(word).caption().medium().build(),
        (_, Some(Face::Symbol(symbol))) => icon(symbol).extent(Length::px(SYMBOL)).build(),
        (_, None) => spacer().build(),
    }
}

fn typed(plain: char, shifted: char, latches: &Latches) -> char {
    let upper = match plain.is_ascii_alphabetic() {
        true => latches.is_upper(),
        false => latches.active_modifiers().shift,
    };
    match upper {
        true => shifted,
        false => plain,
    }
}
