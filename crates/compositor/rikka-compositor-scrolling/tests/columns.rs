use std::time::Duration;

use rikka_compositor_geometry::{Logical, Point, Rect, Size};
use rikka_compositor_scrolling::{Direction, Edge, Frame, Side, Sizing, Spacing, Strip};
use rikka_test_property::{Source, StateMachine, check_machine};

use crate::common::{frame, laid, strip_with};

const MOST_WINDOWS: usize = 12;
const DIRECTIONS: [Direction; 4] = [
    Direction::Left,
    Direction::Right,
    Direction::Up,
    Direction::Down,
];
const EDGES: [Edge; 4] = [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom];
const SIZINGS: [Sizing; 3] = [Sizing::Normal, Sizing::Maximized, Sizing::Fullscreen];

#[derive(Debug)]
enum Operation {
    Insert { next_to: Option<u32> },
    OpenAndClose,
    Remove(u32),
    Activate(u32),
    Focus(Direction),
    Shift(Direction),
    ConsumeOrExpel(Side),
    Swap(u32, u32),
    DropAt(u32, Point<f64, Logical>),
    CycleWidth,
    Resize(u32, Edge, f64),
    Enlarge(u32, Sizing),
    Swipe(Vec<f64>, u64),
    Reframe(Frame),
}

struct Strips {
    strip: Strip<u32>,
    frame: Frame,
    live: Vec<u32>,
    next: u32,
}

fn paneled() -> Frame {
    let full = Rect::new(Point::new(0, 0), Size::new(1000, 800));
    Frame {
        work: Rect::new(Point::new(0, 30), Size::new(1000, 770)),
        full,
        spacing: Spacing { inner: 6, outer: 0 },
    }
}

impl Strips {
    fn new() -> Strips {
        Strips {
            strip: Strip::new(frame()),
            frame: frame(),
            live: Vec::new(),
            next: 1,
        }
    }

    fn window(&self, source: &mut Source) -> u32 {
        match self.live.is_empty() || source.below(8) == 0 {
            true => self.next + 100,
            false => source.pick(&self.live),
        }
    }

    fn tiles(&mut self) -> Vec<(u32, Rect<i32, Logical>)> {
        self.strip.settle();
        self.strip.tiles()
    }

    fn check(&mut self) {
        let tiles = self.tiles();
        assert_eq!(self.tiles(), tiles, "settling twice moved tiles");
        let mut windows: Vec<u32> = self.strip.windows().collect();
        let mut tiled: Vec<u32> = tiles.iter().map(|(window, _)| *window).collect();
        windows.sort_unstable();
        tiled.sort_unstable();
        let mut live = self.live.clone();
        live.sort_unstable();
        assert_eq!(windows, live, "windows held");
        assert_eq!(tiled, live, "windows tiled");
        assert_eq!(
            self.strip
                .active()
                .is_some_and(|active| live.contains(&active)),
            !live.is_empty(),
            "active window {:?}",
            self.strip.active()
        );
        let full = self.frame.full;
        for (at, (window, rect)) in tiles.iter().enumerate() {
            assert!(
                rect.loc.y >= full.loc.y && rect.loc.y + rect.size.h <= full.loc.y + full.size.h,
                "window {window} at {rect:?} leaves the output vertically"
            );
            if let Some((other, _)) = tiles[at + 1..]
                .iter()
                .find(|(_, other)| rect.intersection(*other).is_some())
            {
                panic!("windows {window} and {other} overlap: {tiles:?}");
            }
        }
        let active = self.strip.active();
        if let Some((window, rect)) = tiles.iter().find(|(window, _)| Some(*window) == active) {
            let left = full.loc.x - 1;
            let right = full.loc.x + full.size.w + 1;
            if rect.size.w <= full.size.w {
                assert!(
                    rect.loc.x >= left && rect.loc.x + rect.size.w <= right,
                    "active window {window} at {rect:?} is not shown whole"
                );
            }
        }
    }
}

impl StateMachine for Strips {
    type Operation = Operation;

    fn operation(&self, source: &mut Source) -> Operation {
        if self.live.len() < MOST_WINDOWS && (self.live.is_empty() || source.below(4) == 0) {
            let next_to = (!self.live.is_empty() && source.bool()).then(|| source.pick(&self.live));
            return Operation::Insert { next_to };
        }
        match source.below(13) {
            0 => Operation::OpenAndClose,
            1 => Operation::Remove(self.window(source)),
            2 => Operation::Activate(self.window(source)),
            3 => Operation::Focus(source.pick(&DIRECTIONS)),
            4 => Operation::Shift(source.pick(&DIRECTIONS)),
            5 => Operation::ConsumeOrExpel(source.pick(&[Side::Left, Side::Right])),
            6 => Operation::Swap(self.window(source), self.window(source)),
            7 => Operation::DropAt(
                self.window(source),
                Point::new(
                    f64::from(source.int(-200..=1200i32)),
                    f64::from(source.int(0..=800i32)),
                ),
            ),
            8 => Operation::CycleWidth,
            9 => Operation::Resize(
                self.window(source),
                source.pick(&EDGES),
                f64::from(source.int(-600..=600i32)),
            ),
            10 => Operation::Enlarge(self.window(source), source.pick(&SIZINGS)),
            11 => Operation::Swipe(
                source.vec(1..=6, |source| f64::from(source.int(-400..=400i32))),
                source.int(10..=1000u64),
            ),
            _ => Operation::Reframe(source.pick(&[frame(), paneled()])),
        }
    }

    fn apply(&mut self, operation: &Operation) {
        let strip = &mut self.strip;
        match *operation {
            Operation::Insert { next_to } => {
                let window = self.next;
                self.next += 1;
                strip.insert(window, next_to.as_ref());
                self.live.push(window);
                assert_eq!(strip.active(), Some(window), "opened window is active");
            }
            Operation::OpenAndClose => {
                let before = self.tiles();
                let active = self.strip.active();
                let window = self.next;
                self.next += 1;
                self.strip.insert(window, active.as_ref());
                self.strip.settle();
                assert!(self.strip.remove(&window));
                assert_eq!(self.strip.active(), active, "focus returned");
                assert_eq!(self.tiles(), before, "view returned");
            }
            Operation::Remove(window) => {
                let live = self.live.contains(&window);
                assert_eq!(strip.remove(&window), live);
                self.live.retain(|held| *held != window);
            }
            Operation::Activate(window) => {
                let live = self.live.contains(&window);
                strip.activate(&window);
                if live {
                    assert_eq!(strip.active(), Some(window), "activated window");
                }
            }
            Operation::Focus(direction) => {
                if let Some(focused) = strip.focus(direction) {
                    assert_eq!(strip.active(), Some(focused), "focused window");
                }
            }
            Operation::Shift(direction) => {
                strip.shift(direction);
            }
            Operation::ConsumeOrExpel(side) => {
                strip.consume_or_expel(side);
            }
            Operation::Swap(one, other) => {
                strip.swap(&one, &other);
            }
            Operation::DropAt(window, at) => {
                strip.drop_at(&window, at);
            }
            Operation::CycleWidth => {
                strip.cycle_width();
            }
            Operation::Resize(window, edge, by) => {
                strip.resize(&window, edge, by);
                strip.release();
            }
            Operation::Enlarge(window, sizing) => {
                strip.enlarge(&window, sizing);
            }
            Operation::Swipe(ref moves, lasting) => {
                if strip.swipe_begin() {
                    let step = lasting / moves.len() as u64;
                    for (at, dx) in moves.iter().enumerate() {
                        strip.swipe_update(*dx, Duration::from_millis(step * at as u64));
                    }
                    strip.swipe_end(Duration::from_millis(lasting));
                }
                assert!(!strip.swiping(), "swipe ended");
            }
            Operation::Reframe(frame) => {
                strip.reframe(frame);
                self.frame = frame;
            }
        }
        self.check();
    }
}

#[test]
fn strip_keeps_every_window_tiled_once_without_overlap() {
    check_machine(Strips::new);
}

#[test]
fn consume_and_expel_windows() {
    let mut strip = strip_with(&[1, 2]);
    assert!(strip.consume_or_expel(Side::Left));
    assert_eq!(strip.active(), Some(2));
    assert_eq!(
        laid(&mut strip),
        [(1, [10, 10, 485, 385]), (2, [10, 405, 485, 385])]
    );

    assert!(strip.consume_or_expel(Side::Right));
    assert_eq!(strip.active(), Some(2));
    assert_eq!(
        laid(&mut strip),
        [(1, [10, 10, 485, 780]), (2, [505, 10, 485, 780])]
    );
}

#[test]
fn swapping_keeps_view_offset() {
    let mut strip = strip_with(&[1, 2, 3]);
    assert!(strip.shift(Direction::Left));
    assert_eq!(strip.active(), Some(3));
    assert_eq!(
        laid(&mut strip),
        [
            (1, [-485, 10, 485, 780]),
            (3, [10, 10, 485, 780]),
            (2, [505, 10, 485, 780]),
        ]
    );

    let mut stacked = strip_with(&[1, 2]);
    stacked.consume_or_expel(Side::Left);
    assert!(stacked.shift(Direction::Up));
    assert!(!stacked.shift(Direction::Up));
    assert_eq!(
        laid(&mut stacked),
        [(2, [10, 10, 485, 385]), (1, [10, 405, 485, 385])]
    );
    assert_eq!(stacked.focus(Direction::Down), Some(1));
}

#[test]
fn dropped_window_swaps_or_inserts_column() {
    let mut onto = strip_with(&[1, 2]);
    assert!(onto.drop_at(&1, Point::new(700.0, 400.0)));
    assert_eq!(
        laid(&mut onto),
        [(2, [10, 10, 485, 780]), (1, [505, 10, 485, 780])]
    );

    let mut beyond = strip_with(&[1, 2]);
    beyond.consume_or_expel(Side::Left);
    beyond.settle();
    assert!(beyond.drop_at(&2, Point::new(999.0, 400.0)));
    assert_eq!(beyond.active(), Some(2));
    assert_eq!(
        laid(&mut beyond),
        [(1, [10, 10, 485, 780]), (2, [505, 10, 485, 780])]
    );
}
