use std::rc::Rc;
use std::time::Duration;

use rikka_test_property::{Property, Source};
use rikka_theme::Theme;
use rikka_types::{Key, Modifiers, Point, PointerButton, ScrollDelta, Size};
use rikka_ui::*;
use rikka_widgets::*;

use crate::common::Shown;

const VIEW: Size = Size::new(240.0, 200.0);
const ROW: f32 = 20.0;
const TILE: f32 = 60.0;
const KEYS: [Key; 8] = [
    Key::ArrowDown,
    Key::ArrowUp,
    Key::Home,
    Key::End,
    Key::PageDown,
    Key::PageUp,
    Key::Enter,
    Key::Char('a'),
];

#[derive(Clone, Debug, Default, State)]
struct Listing {
    names: Vec<u64>,
    folder: u64,
    tiles: bool,
    focus: Option<usize>,
    selected: Option<usize>,
    reveal: Option<usize>,
    rearrange: Rearrange,
    place: Place,
}

#[derive(Clone, Debug)]
enum Step {
    List(Vec<u64>),
    Open(u64, Vec<u64>),
    Focus(Option<usize>),
    Select(Option<usize>),
    Reveal(Option<usize>),
    Tiles(bool),
    Rearrange(Rearrange),
    Press(Key),
    Click(Point),
    Scroll(f32),
    Resize(Size),
    Wait(u64),
}

fn names(source: &mut Source) -> Vec<u64> {
    let mut names: Vec<u64> = (0..60).collect();
    source.shuffle(&mut names);
    names.truncate(source.pick(&[0, 0, 1, 3, 12, 60]));
    names
}

fn index(source: &mut Source) -> Option<usize> {
    source.bool().then(|| source.below(70))
}

fn step(source: &mut Source) -> Step {
    match source.below(14) {
        0..=2 => Step::Wait(source.int(1..=200)),
        3 | 4 => Step::List(names(source)),
        5 => Step::Open(source.int(0..=3), names(source)),
        6 => Step::Focus(index(source)),
        7 => Step::Select(index(source)),
        8 => Step::Reveal(index(source)),
        9 => Step::Tiles(source.bool()),
        10 => Step::Rearrange(source.pick(&[Rearrange::Ride, Rearrange::Glide])),
        11 => Step::Press(source.pick(&KEYS)),
        12 => match source.bool() {
            true => Step::Click(Point::new(
                source.float(0.0..=VIEW.width),
                source.float(0.0..=VIEW.height),
            )),
            false => Step::Scroll(source.float(-600.0..=600.0)),
        },
        _ => Step::Resize(Size::new(
            source.float(0.0..=400.0),
            source.float(0.0..=400.0),
        )),
    }
}

fn view(listing: &Listing) -> Element {
    let shown: Rc<[u64]> = listing.names.clone().into();
    let (named, typed) = (Rc::clone(&shown), Rc::clone(&shown));
    let list = lazy_column(shown.len(), move |slot| {
        text(shown[slot.index].to_string()).height(Length::px(ROW))
    })
    .uniform(Length::px(ROW))
    .named(move |at| named[at])
    .typeahead(move |at, query| query.matches(&typed[at].to_string()))
    .rearrange(listing.rearrange)
    .focus(listing.focus)
    .selected(listing.selected)
    .reveals(listing.reveal)
    .on_select(|listing: &mut Listing, at: usize| listing.focus = Some(at))
    .shows(listing.folder)
    .place(&listing.place)
    .fill();
    match listing.tiles {
        true => list.tiles(Length::px(TILE)).build(),
        false => list.build(),
    }
}

fn take(shown: &mut Shown<Listing>, step: Step) {
    let ui = &mut shown.ui;
    match step {
        Step::List(names) => ui.update(|listing| listing.names = names),
        Step::Open(folder, names) => ui.update(|listing| {
            listing.folder = folder;
            listing.names = names;
            listing.place.top();
        }),
        Step::Focus(at) => ui.update(|listing| listing.focus = at),
        Step::Select(at) => ui.update(|listing| listing.selected = at),
        Step::Reveal(at) => ui.update(|listing| listing.reveal = at),
        Step::Tiles(tiles) => ui.update(|listing| listing.tiles = tiles),
        Step::Rearrange(rearrange) => ui.update(|listing| listing.rearrange = rearrange),
        Step::Press(key) => shown.key(key, Modifiers::NONE),
        Step::Click(at) => shown.click(at, PointerButton::Primary, Modifiers::NONE),
        Step::Scroll(down) => shown.wheel(
            Point::new(VIEW.width / 2.0, VIEW.height / 2.0),
            ScrollDelta::from_offset(Point::new(0.0, down)),
        ),
        Step::Resize(size) => ui.set_viewport(size, 1.0),
        Step::Wait(millis) => return shown.frame(Duration::from_millis(millis)),
    }
    shown.frame(Duration::ZERO);
}

#[test]
fn any_change_draws_only_rows_the_list_has() {
    Property::new().cases(256).check(
        |source| source.vec(1..=30, step),
        |steps| {
            let ui = TypedUi::new(Listing::default(), view, Theme::dark());
            let mut shown = Shown::new(ui, VIEW);
            for step in steps {
                take(&mut shown, step);
            }
        },
    );
}
