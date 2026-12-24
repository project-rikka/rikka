use std::time::Duration;

use rikka_test_property::{Property, Source};
use rikka_theme::Theme;
use rikka_types::{Color, Key, Modifiers, Point, PointerButton, ScrollDelta, Size};
use rikka_ui::*;
use rikka_widgets::*;

use crate::common::Shown;

const VIEW: Size = Size::new(420.0, 360.0);
const SETTLED: Duration = Duration::from_secs(20);
const PASSES: usize = 8;

const NAMES: [&str; 5] = ["Apple", "Banana", "Cherry", "日本語", "A rather long name"];

const KEYS: [Key; 17] = [
    Key::Tab,
    Key::Tab,
    Key::Enter,
    Key::Space,
    Key::Escape,
    Key::ArrowUp,
    Key::ArrowDown,
    Key::ArrowLeft,
    Key::ArrowRight,
    Key::Home,
    Key::End,
    Key::PageUp,
    Key::PageDown,
    Key::Backspace,
    Key::Char('a'),
    Key::Char('5'),
    Key::Menu,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Over {
    Nothing,
    Popover,
    Sheet,
    Dialog,
}

#[derive(State)]
struct Gallery {
    shelf: usize,
    names: Vec<String>,
    chosen: usize,
    open: Vec<usize>,
    value: f32,
    color: Color,
    on: bool,
    over: Over,
    enabled: bool,
}

impl Gallery {
    fn new(shelf: usize) -> Gallery {
        Gallery {
            shelf,
            names: NAMES.map(str::to_owned).to_vec(),
            chosen: 0,
            open: vec![0, 1, 2],
            value: 0.5,
            color: Color::rgb(0.2, 0.5, 0.8),
            on: false,
            over: Over::Nothing,
            enabled: true,
        }
    }

    fn close_tab(&mut self, at: usize) {
        if at < self.open.len() {
            self.open.remove(at);
        }
    }
}

fn fruits() -> Vec<MenuItem> {
    vec![
        menu_header("Fruit"),
        menu_item("Pick").on_press(|gallery: &mut Gallery| gallery.on = !gallery.on),
        menu_item("More").items([
            menu_item("Sheet").on_press(|gallery: &mut Gallery| gallery.over = Over::Sheet),
            menu_item("Off").enabled(false),
        ]),
        menu_separator(),
        menu_slider("Value", 0.5, 0.0..=1.0)
            .on_change(|gallery: &mut Gallery, value: f32| gallery.value = value),
    ]
}

fn pickers(gallery: &Gallery) -> Vec<Element> {
    vec![
        combo(gallery.chosen)
            .options(gallery.names.clone())
            .on_select(|gallery: &mut Gallery, row: usize| gallery.chosen = row)
            .enabled(gallery.enabled)
            .width(140.0)
            .build(),
        dropdown(gallery.chosen)
            .options(gallery.names.clone())
            .on_select(|gallery: &mut Gallery, row: usize| gallery.chosen = row)
            .build(),
        menu_button(text("Menu"), fruits).build(),
        menu_bar()
            .menu("File", fruits())
            .menu("Edit", fruits())
            .build(),
        context_area(text("ground"), fruits).build(),
    ]
}

fn controls(gallery: &Gallery) -> Vec<Element> {
    let toggle = |gallery: &mut Gallery, on: bool| gallery.on = on;
    vec![
        slider(gallery.value)
            .step(0.1)
            .on_change(|gallery: &mut Gallery, value: f32| gallery.value = value)
            .enabled(gallery.enabled)
            .width(160.0)
            .build(),
        number_field(gallery.value)
            .range(0.0..=10.0)
            .on_commit(|gallery: &mut Gallery, value: f32| gallery.value = value)
            .width(100.0)
            .build(),
        switch(gallery.on).on_toggle(toggle).build(),
        checkbox(gallery.on)
            .label(text("Check"))
            .on_toggle(toggle)
            .build(),
        segmented(gallery.chosen % 3)
            .segments(["One", "Two", "Three"])
            .on_select(|gallery: &mut Gallery, at: usize| gallery.chosen = at)
            .build(),
        color_well(gallery.color)
            .alpha(true)
            .on_change(|gallery: &mut Gallery, color: Color| gallery.color = color)
            .build(),
        progress(gallery.value.clamp(0.0, 1.0)).width(120.0).build(),
        collapsible(gallery.on.then(|| text("Folded away"))).build(),
    ]
}

fn collections(gallery: &Gallery) -> Vec<Element> {
    let items = gallery.names.iter().enumerate().map(|(row, name)| {
        list_item(name.clone())
            .keyed(row)
            .check(gallery.on)
            .on_check(|gallery: &mut Gallery, on: bool| gallery.on = on)
            .menu(fruits)
    });
    vec![
        tabs(gallery.chosen.min(gallery.open.len().saturating_sub(1)))
            .items(
                gallery
                    .open
                    .iter()
                    .map(|name| tab(NAMES[name % NAMES.len()]).closable(true)),
            )
            .on_select(|gallery: &mut Gallery, at: usize| gallery.chosen = at)
            .on_close(Gallery::close_tab)
            .on_new(|gallery: &mut Gallery| gallery.open.push(gallery.open.len()))
            .build(),
        list(items).height(120.0).fill_width().build(),
        split(
            Axis::Horizontal,
            gallery.value.clamp(0.0, 1.0),
            text("Left"),
            text("Right"),
        )
        .on_resize(|gallery: &mut Gallery, ratio: f32| gallery.value = ratio)
        .height(60.0)
        .fill_width()
        .build(),
    ]
}

fn gallery_view(gallery: &Gallery) -> impl View {
    let close = |gallery: &mut Gallery| gallery.over = Over::Nothing;
    let mut shown = match gallery.shelf {
        0 => pickers(gallery),
        1 => controls(gallery),
        _ => collections(gallery),
    };
    shown.push(
        button("Open")
            .on_press(|gallery: &mut Gallery| gallery.over = Over::Popover)
            .build(),
    );
    match gallery.over {
        Over::Nothing => {}
        Over::Popover => shown.push(
            popover(column_of(pickers(gallery)))
                .on_dismiss(close)
                .build(),
        ),
        Over::Sheet => shown.push(
            sheet(column_of(controls(gallery)))
                .on_dismiss(close)
                .build(),
        ),
        Over::Dialog => shown.push(
            dialog("Rename", text("Body"))
                .cancel("Cancel", close)
                .accept("Rename", close)
                .build(),
        ),
    }
    scrollable(column_of(shown).gap(6.0).fill_width()).fill()
}

#[derive(Debug)]
enum Step {
    Key(Key, bool),
    Press { at: Point, secondary: bool },
    Drag { from: Point, to: Point },
    Hover(Point),
    Leave,
    Wheel { at: Point, notches: f32 },
    Names(usize),
    Value(f32),
    Enable(bool),
    Over(Over),
    Resize(Size),
    Wait(Duration),
}

fn point(source: &mut Source) -> Point {
    Point::new(source.float(-5.0..=430.0), source.float(-5.0..=370.0))
}

fn step(source: &mut Source) -> Step {
    match source.below(20) {
        0..=4 => Step::Key(source.pick(&KEYS), source.chance(0.2)),
        5..=8 => Step::Press {
            at: point(source),
            secondary: source.chance(0.2),
        },
        9 | 10 => Step::Drag {
            from: point(source),
            to: point(source),
        },
        11 => Step::Hover(point(source)),
        12 => Step::Leave,
        13 => Step::Wheel {
            at: point(source),
            notches: source.float(-4.0..=4.0),
        },
        14 => Step::Names(source.below(NAMES.len() + 1)),
        15 => match source.bool() {
            true => Step::Value(source.any_float()),
            false => Step::Enable(source.bool()),
        },
        16 => Step::Over(source.pick(&[Over::Nothing, Over::Popover, Over::Sheet, Over::Dialog])),
        17 => Step::Resize(Size::new(
            source.float(1.0..=600.0),
            source.float(1.0..=500.0),
        )),
        _ => Step::Wait(Duration::from_millis(source.pick(&[1, 16, 120, 900]))),
    }
}

fn take(shown: &mut Shown<Gallery>, step: Step) {
    match step {
        Step::Key(key, shift) => shown.key(
            key,
            Modifiers {
                shift,
                ..Modifiers::NONE
            },
        ),
        Step::Press { at, secondary } => {
            let button = match secondary {
                true => PointerButton::Secondary,
                false => PointerButton::Primary,
            };
            shown.click(at, button, Modifiers::NONE);
        }
        Step::Drag { from, to } => shown.drag(from, to),
        Step::Hover(at) => {
            shown.ui.handle_event(Event::PointerMoved(at));
        }
        Step::Leave => {
            shown.ui.handle_event(Event::PointerLeft);
        }
        Step::Wheel { at, notches } => shown.wheel(at, ScrollDelta::from_up(notches)),
        Step::Names(count) => shown.ui.update(|gallery| {
            gallery.names = NAMES[..count].iter().map(|name| (*name).into()).collect();
        }),
        Step::Value(value) => shown.ui.update(|gallery| gallery.value = value),
        Step::Enable(enabled) => shown.ui.update(|gallery| gallery.enabled = enabled),
        Step::Over(over) => shown.ui.update(|gallery| gallery.over = over),
        Step::Resize(view) => shown.ui.set_viewport(view, 1.0),
        Step::Wait(by) => shown.frame(by),
    }
}

#[test]
fn any_input_leaves_every_control_at_rest() {
    Property::new().cases(96).check(
        |source| (source.below(3), source.vec(1..=30, step)),
        |(shelf, steps)| {
            let ui = TypedUi::new(Gallery::new(shelf), gallery_view, Theme::dark());
            let mut shown = Shown::new(ui, VIEW);
            shown.frame(SETTLED);
            for step in steps {
                take(&mut shown, step);
            }
            shown.ui.handle_event(Event::PointerLeft);
            for _ in 0..PASSES {
                shown.frame(SETTLED);
            }
            assert!(!shown.ui.needs_render(), "something never comes to rest");
            assert_eq!(shown.ui.next_wake(), None, "something keeps waking");
        },
    );
}
