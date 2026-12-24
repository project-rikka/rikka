use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

use rikka_renderer::Scene;
use rikka_test_property::{Property, Source};
use rikka_theme::Theme;
use rikka_types::{Modifiers, Point, PointerButton, ScrollDelta, Size};
use rikka_ui::*;
use rikka_widgets::*;

const VIEW: Size = Size::new(4000.0, 400.0);
const ROW: f32 = 24.0;
const FRAME: Duration = Duration::from_millis(16);
const SETTLE_FRAMES: usize = 60;
const WATCHED_FRAMES: usize = 30;
const EXACT: f32 = 1.0;
const TOP_LEVEL: u64 = 12;
const LONG: u64 = 60;
const SHORT: u64 = 3;
const SPACED: f32 = 8.0;
const COLUMNS: usize = 5;

struct Row {
    name: u64,
}

impl Widget for Row {
    type State = ();

    fn layout(&self) -> Layout {
        Layout::row().size(Length::px(self.name as f32), Length::px(ROW))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Presses {
    List,
    Cell,
}

#[derive(Debug)]
struct Folder {
    name: u64,
    children: Vec<Folder>,
}

#[derive(State)]
struct Files {
    folders: Rc<Vec<Folder>>,
    open: BTreeSet<u64>,
    focus: Option<u64>,
    presses: Presses,
    gap: f32,
    place: Place,
}

impl Files {
    fn rows(&self) -> Vec<u64> {
        fn walk(folders: &[Folder], open: &BTreeSet<u64>, rows: &mut Vec<u64>) {
            for folder in folders {
                rows.push(folder.name);
                if open.contains(&folder.name) {
                    walk(&folder.children, open, rows);
                }
            }
        }
        let mut rows = Vec::new();
        walk(&self.folders, &self.open, &mut rows);
        rows
    }

    fn toggle(&mut self, name: u64) {
        if !self.open.remove(&name) {
            self.open.insert(name);
        }
    }
}

fn numbered(next: &mut u64, lengths: &[u64]) -> Vec<Folder> {
    let Some((length, deeper)) = lengths.split_first() else {
        return Vec::new();
    };
    (0..*length)
        .map(|at| {
            *next += 1;
            let name = *next;
            let deeper = match (deeper, at % 2) {
                ([_, rest @ ..], 0) => [&[LONG], rest].concat(),
                ([_, rest @ ..], _) => [&[SHORT], rest].concat(),
                ([], _) => Vec::new(),
            };
            let children = match at < 4 || length == &TOP_LEVEL {
                true => numbered(next, &deeper),
                false => Vec::new(),
            };
            Folder { name, children }
        })
        .collect()
}

fn files_view(files: &Files) -> Element {
    let rows: Rc<[u64]> = files.rows().into();
    let named = Rc::clone(&rows);
    let focus = files
        .focus
        .and_then(|focus| rows.iter().position(|name| *name == focus));
    let drawn = Rc::clone(&rows);
    let presses = files.presses;
    let list = lazy_column(rows.len(), move |slot| {
        let name = drawn[slot.index];
        let row = container(Element::new(Row { name }))
            .height(ROW)
            .fill_width();
        match presses {
            Presses::Cell => row
                .on_press(move |files: &mut Files| files.toggle(name))
                .build(),
            Presses::List => row.build(),
        }
    })
    .uniform(ROW)
    .gap(files.gap)
    .named(move |index| named[index])
    .place(&files.place)
    .lit(true)
    .fill();
    match presses {
        Presses::Cell => list.build(),
        Presses::List => list
            .focus(focus)
            .on_focus(move |files: &mut Files, index: usize, _: Modifiers| {
                files.focus = Some(rows[index]);
                files.toggle(rows[index]);
            })
            .build(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Seen {
    top: f32,
    from: f32,
    to: f32,
}

type Picture = BTreeMap<u64, Seen>;

fn numbers(rect: &str) -> Option<[f32; 4]> {
    let mut parts = rect.split(' ');
    let x = parts.next()?.parse().ok()?;
    let y = parts.next()?.parse().ok()?;
    let (width, height) = parts.next()?.split_once('x')?;
    Some([x, y, width.parse().ok()?, height.parse().ok()?])
}

fn seen_row(line: &str) -> Option<(u64, Seen)> {
    let line = line.trim_start().strip_prefix("Row [")?;
    if line.ends_with("culled") {
        return None;
    }
    let [_, top, width, height] = numbers(line.split(']').next()?)?;
    let clip = line
        .split_once("clip [")
        .and_then(|(_, clip)| numbers(clip.split(']').next()?));
    let (from, to) = match clip {
        Some([_, y, _, tall]) => (top.max(y), (top + height).min(y + tall)),
        None => (top, top + height),
    };
    let (from, to) = (from.max(0.0), to.min(VIEW.height));
    (to - from > EXACT).then_some((width.round() as u64, Seen { top, from, to }))
}

struct Explorer {
    ui: TypedUi<Files>,
    scene: Scene,
    now: Instant,
}

impl Explorer {
    fn new(presses: Presses) -> Explorer {
        Explorer::spaced(presses, 0.0)
    }

    fn spaced(presses: Presses, gap: f32) -> Explorer {
        let files = Files {
            folders: Rc::new(numbered(&mut 0, &[TOP_LEVEL, LONG, LONG])),
            open: BTreeSet::new(),
            focus: None,
            presses,
            gap,
            place: Place::new(),
        };
        let mut ui = TypedUi::new(files, files_view, Theme::dark());
        ui.set_viewport(VIEW, 1.0);
        let mut explorer = Explorer {
            ui,
            scene: Scene::new(),
            now: Instant::now(),
        };
        explorer.settle();
        explorer
    }

    fn frame(&mut self, by: Duration) -> Picture {
        self.now += by;
        self.ui.request_frame();
        self.ui
            .render(Rendering::new(&mut self.scene).with_time(self.now));
        let dump = self.ui.dump();
        let mut picture = Picture::new();
        for (name, seen) in dump.lines().filter_map(seen_row) {
            let twice = picture.insert(name, seen);
            assert_eq!(twice, None, "row {name} is drawn twice");
        }
        picture
    }

    fn settle(&mut self) -> Picture {
        (0..SETTLE_FRAMES)
            .map(|_| self.frame(FRAME))
            .last()
            .unwrap_or_default()
    }

    fn press_at(&mut self, along: f32) {
        let position = Point::new(2.0, along);
        for event in [
            Event::PointerMoved(position),
            Event::PointerPressed {
                position,
                button: PointerButton::Primary,
                modifiers: Modifiers::NONE,
            },
            Event::PointerReleased {
                position,
                button: PointerButton::Primary,
                modifiers: Modifiers::NONE,
            },
        ] {
            self.ui.handle_event(event);
        }
    }

    fn press(&mut self, name: u64) -> f32 {
        let seen = self.frame(Duration::ZERO)[&name];
        self.press_at((seen.from + seen.to) / 2.0);
        seen.top
    }

    fn scroll(&mut self, by: f32) {
        self.ui.handle_event(Event::Scroll {
            source: ScrollSource::Wheel,
            position: Point::new(2.0, VIEW.height / 2.0),
            delta: ScrollDelta::from_offset(Point::new(0.0, by)),
            modifiers: Modifiers::NONE,
        });
    }

    fn scroll_to(&mut self, name: u64, along: f32) {
        let at = self
            .ui
            .state()
            .rows()
            .iter()
            .position(|row| *row == name)
            .expect("listed row");
        self.scroll(at as f32 * ROW - along - self.offset());
        self.settle();
    }

    fn offset(&self) -> f32 {
        self.ui.state().place.get().offset
    }

    fn open(&mut self, name: u64) {
        self.ui.update(|files| files.toggle(name));
        self.settle();
    }

    fn folder(&self, at: usize) -> u64 {
        self.ui.state().folders[at].name
    }

    fn child(&self, folder: usize, at: usize) -> u64 {
        self.ui.state().folders[folder].children[at].name
    }

    fn assert_settled(&mut self) {
        let picture = self.settle();
        let offset = self.offset();
        let rows = self.ui.state().rows();
        for (at, name) in rows.iter().enumerate() {
            let top = at as f32 * ROW - offset;
            let shown = top.max(0.0) + 2.0 * EXACT < (top + ROW).min(VIEW.height);
            match picture.get(name) {
                Some(seen) => assert!(
                    (seen.top - top).abs() < EXACT,
                    "row {name} rests at {} instead of {top}",
                    seen.top
                ),
                None => assert!(!shown, "row {name} is missing at {top}"),
            }
        }
        assert!(picture.keys().all(|name| rows.contains(name)));
    }
}

fn assert_whole(picture: &Picture, context: &str) {
    let mut rows: Vec<(&u64, &Seen)> = picture.iter().collect();
    rows.sort_by(|(_, one), (_, other)| one.from.total_cmp(&other.from));
    if let Some((name, first)) = rows.first() {
        assert!(
            first.from < 2.0 * EXACT,
            "{context}: nothing is drawn above row {name} at {}",
            first.from
        );
    }
    for pair in rows.windows(2) {
        let ((above, upper), (below, lower)) = (pair[0], pair[1]);
        assert!(
            (upper.to - lower.from).abs() < 2.0 * EXACT,
            "{context}: row {above} ends at {} but row {below} begins at {}",
            upper.to,
            lower.from
        );
    }
}

fn assert_unmoved(before: &Picture, after: &Picture, context: &str) {
    let names: BTreeSet<&u64> = before.keys().chain(after.keys()).collect();
    for name in names {
        let edges = |picture: &Picture| picture.get(name).map_or(0.0, |seen| seen.to - seen.from);
        assert!(
            (edges(before) - edges(after)).abs() < 2.0 * EXACT,
            "{context}: row {name} jumps from {:?} to {:?}",
            before.get(name),
            after.get(name)
        );
        if let (Some(was), Some(is)) = (before.get(name), after.get(name)) {
            assert!(
                (was.top - is.top).abs() < EXACT,
                "{context}: row {name} jumps from {} to {}",
                was.top,
                is.top
            );
        }
    }
}

struct Case {
    name: &'static str,
    along: f32,
    folder: usize,
    opened: bool,
}

const CASES: [Case; 6] = [
    Case {
        name: "long folder opened in the upper half",
        along: 48.0,
        folder: 6,
        opened: false,
    },
    Case {
        name: "long folder opened in the lower half",
        along: 312.0,
        folder: 6,
        opened: false,
    },
    Case {
        name: "short folder opened in the upper half",
        along: 48.0,
        folder: 5,
        opened: false,
    },
    Case {
        name: "long folder closed in the upper half",
        along: 48.0,
        folder: 6,
        opened: true,
    },
    Case {
        name: "long folder closed in the lower half",
        along: 312.0,
        folder: 6,
        opened: true,
    },
    Case {
        name: "short folder closed in the upper half",
        along: 48.0,
        folder: 5,
        opened: true,
    },
];

#[test]
fn pressed_folder_stays_put_while_its_rows_unfold_in_place() {
    for presses in [Presses::List, Presses::Cell] {
        for case in CASES {
            let context = format!("{} ({presses:?})", case.name);
            let mut explorer = Explorer::new(presses);
            for long in [0, 2, 8, 10] {
                explorer.open(explorer.folder(long));
            }
            let folder = explorer.folder(case.folder);
            if case.opened {
                explorer.open(folder);
            }
            explorer.scroll_to(folder, case.along);
            let children: Vec<u64> = explorer.ui.state().folders[case.folder]
                .children
                .iter()
                .map(|child| child.name)
                .collect();

            let before = explorer.frame(Duration::ZERO);
            let top = explorer.press(folder);
            assert!((top - case.along).abs() < EXACT, "{context}: at {top}");
            assert_unmoved(&before, &explorer.frame(Duration::ZERO), &context);

            let mut unfolded = 0;
            for frame in 0..WATCHED_FRAMES {
                let picture = explorer.frame(FRAME);
                assert_whole(&picture, &context);
                assert!(
                    (picture[&folder].top - top).abs() < EXACT,
                    "{context}: the folder moved to {} at frame {frame}",
                    picture[&folder].top
                );
                let shown: Vec<(usize, &Seen)> = children
                    .iter()
                    .enumerate()
                    .filter_map(|(at, child)| Some((at, picture.get(child)?)))
                    .collect();
                for (at, seen) in &shown {
                    let place = top + ROW * (*at as f32 + 1.0);
                    assert!(
                        (seen.top - place).abs() < EXACT,
                        "{context}: child {at} slid to {} from {place} at frame {frame}",
                        seen.top
                    );
                }
                let order: Vec<usize> = shown.iter().map(|(at, _)| *at).collect();
                assert_eq!(order, (0..shown.len()).collect::<Vec<_>>(), "{context}");
                if frame > 0 {
                    match case.opened {
                        true => assert!(shown.len() <= unfolded, "{context}: grew while closing"),
                        false => assert!(shown.len() >= unfolded, "{context}: shrank opening"),
                    }
                }
                unfolded = shown.len();
            }
            explorer.assert_settled();
        }
    }
}

#[test]
fn folder_toggled_from_the_keyboard_stays_put() {
    let mut explorer = Explorer::new(Presses::List);
    for long in [0, 2, 8] {
        explorer.open(explorer.folder(long));
    }
    let folder = explorer.folder(6);
    explorer.scroll_to(folder, 48.0);
    explorer.ui.update(|files| {
        files.focus = Some(folder);
        files.toggle(folder);
    });
    for _ in 0..WATCHED_FRAMES {
        let picture = explorer.frame(FRAME);
        assert_whole(&picture, "keyboard");
        assert!((picture[&folder].top - 48.0).abs() < EXACT);
    }
    explorer.assert_settled();
}

#[test]
fn folder_inside_one_still_unfolding_opens_without_a_jump() {
    let mut explorer = Explorer::new(Presses::List);
    let (outer, inner) = (explorer.folder(2), explorer.child(2, 0));
    explorer.press(outer);
    for _ in 0..5 {
        explorer.frame(FRAME);
    }
    let before = explorer.frame(FRAME);
    let top = explorer.press(inner);
    assert_unmoved(&before, &explorer.frame(Duration::ZERO), "nested");
    for _ in 0..WATCHED_FRAMES {
        let picture = explorer.frame(FRAME);
        assert_whole(&picture, "nested");
        assert!((picture[&inner].top - top).abs() < EXACT);
    }
    explorer.assert_settled();
}

#[test]
fn row_pressed_in_flight_is_the_row_drawn_there() {
    let mut explorer = Explorer::new(Presses::List);
    let (opened, below) = (explorer.folder(2), explorer.folder(3));
    explorer.press(opened);
    for _ in 0..4 {
        explorer.frame(FRAME);
    }
    let picture = explorer.frame(FRAME);
    assert!(picture[&below].top > ROW * 3.0 + EXACT, "still travelling");
    explorer.press(below);
    assert!(explorer.ui.state().open.contains(&below));
}

#[test]
fn space_between_rows_takes_no_press_in_flight() {
    let mut explorer = Explorer::spaced(Presses::List, SPACED);
    let opened = explorer.folder(2);
    explorer.press(opened);
    explorer.frame(Duration::ZERO);
    explorer.frame(FRAME);
    explorer.press_at(ROW + SPACED / 2.0);
    assert_eq!(explorer.ui.state().open, BTreeSet::from([opened]));
}

#[derive(State)]
struct Tiles {
    names: Vec<u64>,
    focus: usize,
    place: Place,
}

fn tiles_view(tiles: &Tiles) -> Element {
    let names: Rc<[u64]> = tiles.names.clone().into();
    lazy_grid(COLUMNS, names.len(), |_| Element::new(Row { name: 1 }))
        .uniform(ROW)
        .named(move |index| names[index])
        .focus(tiles.focus)
        .place(&tiles.place)
        .fill()
        .build()
}

#[test]
fn focused_tile_keeps_its_place_when_tiles_arrive_below_it() {
    let (scrolled, arriving) = (40 * COLUMNS, 30 * COLUMNS as u64);
    let focus = scrolled + COLUMNS;
    let tiles = Tiles {
        names: (0..1000).collect(),
        focus,
        place: Place::new(),
    };
    let place = tiles.place.clone();
    let mut ui = TypedUi::new(tiles, tiles_view, Theme::dark());
    ui.set_viewport(VIEW, 1.0);
    let (mut scene, mut now) = (Scene::new(), Instant::now());
    let mut settle = |ui: &mut TypedUi<Tiles>| {
        for _ in 0..SETTLE_FRAMES {
            now += FRAME;
            ui.request_frame();
            ui.render(Rendering::new(&mut scene).with_time(now));
        }
    };
    settle(&mut ui);
    let to_focus = (scrolled / COLUMNS) as f32 * ROW - place.get().offset;
    ui.handle_event(Event::Scroll {
        source: ScrollSource::Wheel,
        position: Point::new(2.0, VIEW.height / 2.0),
        delta: ScrollDelta::from_offset(Point::new(0.0, to_focus)),
        modifiers: Modifiers::NONE,
    });
    settle(&mut ui);
    let before = place.get().offset;
    ui.update(|tiles| {
        let below = focus + COLUMNS;
        tiles.names.splice(below..below, 5000..5000 + arriving);
    });
    settle(&mut ui);
    let after = place.get().offset;
    assert!(
        (after - before).abs() < EXACT,
        "the view moved from {before} to {after}"
    );
}

#[test]
fn collapsing_everything_from_deep_inside_is_continuous() {
    let mut explorer = Explorer::new(Presses::List);
    for long in [0, 2, 4, 6] {
        explorer.open(explorer.folder(long));
    }
    explorer.scroll_to(explorer.child(4, 30), 0.0);
    let before = explorer.frame(Duration::ZERO);
    explorer.ui.update(|files| files.open.clear());
    assert_unmoved(&before, &explorer.frame(Duration::ZERO), "collapse all");
    for _ in 0..WATCHED_FRAMES {
        assert_whole(&explorer.frame(FRAME), "collapse all");
    }
    explorer.assert_settled();
}

#[test]
fn scrolling_while_a_long_folder_opens_leaves_no_holes() {
    let mut explorer = Explorer::new(Presses::List);
    explorer.press(explorer.folder(2));
    for frame in 0..WATCHED_FRAMES {
        if frame == 6 {
            explorer.scroll(320.0);
        }
        assert_whole(&explorer.frame(FRAME), "scrolled");
    }
    explorer.assert_settled();
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Press(f32),
    CollapseAll,
    Scroll(f32),
}

fn steps(source: &mut Source) -> (Presses, Vec<(Step, usize)>) {
    let presses = source.pick(&[Presses::List, Presses::Cell]);
    let steps = source.vec(1..=8, |source| {
        let step = match source.int(0..=9u32) {
            0..=6 => Step::Press(source.float(0.0..=VIEW.height - 1.0)),
            7 => Step::CollapseAll,
            _ => Step::Scroll(source.float(-900.0..=900.0)),
        };
        (step, source.int(0..=14usize))
    });
    (presses, steps)
}

#[test]
fn folders_toggled_at_any_moment_never_jump_overlap_or_leave_holes() {
    Property::new().cases(96).check(steps, |(presses, steps)| {
        let mut explorer = Explorer::new(presses);
        for (step, frames) in steps {
            let context = format!("{step:?}");
            match step {
                Step::Scroll(by) => {
                    explorer.scroll(by);
                    explorer.settle();
                }
                Step::Press(_) | Step::CollapseAll => {
                    let before = explorer.frame(Duration::ZERO);
                    match step {
                        Step::Press(along) => {
                            let cut = before.values().any(|seen| {
                                (seen.from..seen.to).contains(&along)
                                    && seen.to - seen.from < ROW - EXACT
                            });
                            if cut {
                                continue;
                            }
                            explorer.press_at(along);
                        }
                        _ => explorer.ui.update(|files| files.open.clear()),
                    }
                    assert_unmoved(&before, &explorer.frame(Duration::ZERO), &context);
                }
            }
            for _ in 0..frames {
                assert_whole(&explorer.frame(FRAME), &context);
            }
        }
        explorer.assert_settled();
    });
}
