use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use rikka_renderer::Scene;
use rikka_test_property::{Property, Source};
use rikka_theme::Theme;
use rikka_types::{Modifiers, Point, ScrollDelta, Size};
use rikka_ui::*;
use rikka_widgets::{column, *};

use super::drawn::{Drawn, DrawnRow};

const VIEW: Size = Size::new(600.0, 500.0);
const FRAME: Duration = Duration::from_millis(16);
const PREFETCHING: Duration = Duration::from_secs(1);
const SETTLE_FRAMES: usize = 90;
const COAST_FRAMES: usize = 180;
const STREAMED_FRAMES: usize = 60;
const STREAMED: f32 = 12.0;
const STILL: f32 = 1.0;
const PADDING: Space = Space::TIGHT;
const WAITING: u64 = 1_000_000;
const OLDER: u64 = 2_000_000;

type PartId = (u64, usize);

#[derive(Clone, Debug, PartialEq)]
struct Line {
    name: u64,
    parts: Vec<f32>,
    live: bool,
}

impl Line {
    fn new(name: u64, parts: Vec<f32>) -> Line {
        Line {
            name,
            parts,
            live: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Host {
    Collection,
    Scrollable,
}

#[derive(State)]
struct Talk {
    lines: Tracked<Rc<Vec<Line>>>,
    dock: Tracked<f32>,
    #[untracked]
    host: Host,
    #[untracked]
    drawn: Rc<Drawn<PartId>>,
    #[untracked]
    place: Place,
}

fn line_view(line: &Line, drawn: &Rc<Drawn<PartId>>) -> Element {
    let parts = line.parts.iter().enumerate().map(|(at, height)| {
        Element::new(DrawnRow {
            name: (line.name, at),
            height: *height,
            drawn: Rc::clone(drawn),
        })
    });
    let body = column_of(parts).fill_width();
    match line.live {
        true => container(body).fill_width().build(),
        false => body.build(),
    }
}

fn talk_view(talk: &Talk) -> Element {
    let lines = Rc::clone(&talk.lines);
    let drawn = Rc::clone(&talk.drawn);
    let list = match talk.host {
        Host::Collection => {
            let names = Rc::clone(&lines);
            lazy_column(lines.len(), move |slot| {
                line_view(&lines[slot.index], &drawn)
            })
            .named(move |index| names[index].name)
            .gravity(Gravity::End)
            .padding(PADDING)
            .estimate(Length::px(120.0))
            .follow(true)
            .place(&talk.place)
            .grow(1.0)
            .fill_width()
            .build()
        }
        Host::Scrollable => {
            let rows = lines
                .iter()
                .map(|line| line_view(line, &drawn).keyed(line.name));
            scrollable(column_of(rows).padding(PADDING).fill_width())
                .follow(true)
                .place(&talk.place)
                .grow(1.0)
                .fill_width()
                .build()
        }
    };
    column! {
        list;
        spacer().height(Length::px(*talk.dock)).fill_width();
    }
    .fill()
    .build()
}

#[derive(Clone, Debug)]
enum Change {
    Stream(f32),
    Paragraph(f32),
    Append(Vec<Vec<f32>>),
    Settle,
    Burst(Vec<Vec<f32>>),
    Resize { back: usize, by: f32 },
    Replace { back: usize, parts: Vec<f32> },
    Remove { back: usize },
    Older(Vec<Vec<f32>>),
    Dock(f32),
}

impl Change {
    fn shrinks(&self) -> bool {
        matches!(
            self,
            Change::Settle
                | Change::Burst(_)
                | Change::Resize { .. }
                | Change::Replace { .. }
                | Change::Remove { .. }
                | Change::Dock(_)
        )
    }
}

fn parts(source: &mut Source) -> Vec<f32> {
    match source.below(5) {
        0 => vec![f32::from(source.int(800..=4000u16))],
        1 => source.vec(6..=30, |source| f32::from(source.int(20..=120u16))),
        _ => source.vec(1..=3, |source| f32::from(source.int(20..=160u16))),
    }
}

fn change(source: &mut Source) -> Change {
    match source.below(14) {
        0..=3 => Change::Stream(f32::from(source.int(1..=60u16))),
        4 => Change::Stream(f32::from(source.int(200..=3000u16))),
        5 => Change::Paragraph(f32::from(source.int(20..=400u16))),
        6 => Change::Append(source.vec(1..=3, parts)),
        7 => Change::Settle,
        8 => Change::Burst(source.vec(1..=12, parts)),
        9 => Change::Resize {
            back: source.below(12),
            by: f32::from(source.int(-300..=600i16)),
        },
        10 => Change::Replace {
            back: source.below(8),
            parts: parts(source),
        },
        11 => Change::Remove {
            back: source.below(8),
        },
        12 => Change::Older(source.vec(1..=40, parts)),
        _ => Change::Dock(f32::from(source.int(40..=200u16))),
    }
}

struct Session {
    ui: TypedUi<Talk>,
    scene: Scene,
    now: Instant,
    next: u64,
}

impl Session {
    fn open(host: Host, place: Place, opening: &[Vec<f32>]) -> Session {
        let mut lines: Vec<Line> = (0..)
            .zip(opening)
            .map(|(name, parts)| Line::new(name, parts.clone()))
            .collect();
        let next = lines.len() as u64 + 1;
        lines.push(Line {
            live: true,
            ..Line::new(next - 1, vec![40.0])
        });
        lines.push(Line::new(WAITING, vec![60.0]));
        let talk = Talk {
            lines: Tracked::new(Rc::new(lines)),
            dock: Tracked::new(80.0),
            host,
            drawn: Rc::default(),
            place,
        };
        let mut ui = TypedUi::new(talk, talk_view, Theme::dark());
        ui.set_viewport(VIEW, 1.0);
        let mut session = Session {
            ui,
            scene: Scene::new(),
            now: Instant::now(),
            next,
        };
        session.settle();
        session
    }

    fn frame(&mut self) {
        self.now += FRAME;
        self.ui.state().drawn.clear();
        self.ui.request_frame();
        self.ui
            .render(Rendering::new(&mut self.scene).with_time(self.now));
        if self.ui.wants_prefetch() {
            self.ui
                .prefetch(&mut self.scene, Instant::now() + PREFETCHING);
        }
    }

    fn moves(&mut self) -> Vec<(PartId, f32, f32)> {
        let before = self.drawn();
        self.frame();
        let after = self.drawn();
        before
            .iter()
            .filter_map(|(id, was)| Some((*id, was.y(), after.get(id)?.y())))
            .collect()
    }

    fn rises(&mut self) {
        for (id, was, is) in self.moves() {
            assert!(
                is >= was - STILL,
                "{id:?} was pulled back from {was} to {is} while the reader scrolled up"
            );
        }
    }

    fn settle(&mut self) {
        for _ in 0..SETTLE_FRAMES {
            self.frame();
        }
    }

    fn apply(&mut self, change: &Change) {
        let mut next = self.next;
        self.ui.update(|talk| {
            let mut lines = talk.lines.to_vec();
            let mut append = |lines: &mut Vec<Line>, rows: &[Vec<f32>]| {
                let waiting = lines.iter().position(|line| line.name == WAITING);
                lines.retain(|line| line.name != WAITING);
                for parts in rows {
                    lines.push(Line {
                        live: true,
                        ..Line::new(next, parts.clone())
                    });
                    next += 1;
                }
                if waiting.is_some() {
                    lines.push(Line::new(WAITING, vec![60.0]));
                }
            };
            let last = |lines: &mut Vec<Line>| {
                lines
                    .iter()
                    .rposition(|line| line.name != WAITING)
                    .expect("a said line")
            };
            match change {
                Change::Stream(by) => {
                    let at = last(&mut lines);
                    *lines[at].parts.last_mut().expect("parts") += by;
                }
                Change::Paragraph(height) => {
                    let at = last(&mut lines);
                    lines[at].parts.push(*height);
                }
                Change::Append(rows) => append(&mut lines, rows),
                Change::Settle => {
                    lines.retain(|line| line.name != WAITING);
                    lines.iter_mut().for_each(|line| line.live = false);
                }
                Change::Burst(rows) => {
                    lines.iter_mut().for_each(|line| line.live = false);
                    append(&mut lines, rows);
                }
                Change::Resize { back, by } => {
                    let at = last(&mut lines).saturating_sub(*back);
                    let part = lines[at].parts.last_mut().expect("parts");
                    *part = (*part + by).max(10.0);
                }
                Change::Replace { back, parts } => {
                    let at = last(&mut lines).saturating_sub(*back);
                    lines[at] = Line::new(next, parts.clone());
                    next += 1;
                }
                Change::Remove { back } => {
                    let at = last(&mut lines).saturating_sub(*back);
                    if lines.len() > 6 {
                        lines.remove(at);
                    }
                }
                Change::Older(rows) => {
                    let older: Vec<Line> = rows
                        .iter()
                        .map(|parts| {
                            next += 1;
                            Line::new(OLDER + next, parts.clone())
                        })
                        .collect();
                    lines.splice(0..0, older);
                }
                Change::Dock(height) => talk.dock.set(*height),
            }
            talk.lines.set(Rc::new(lines));
        });
        self.next = next;
    }

    fn scroll(&mut self, by: f32, source: ScrollSource) {
        self.ui.handle_event(Event::Scroll {
            position: Point::new(VIEW.width / 2.0, VIEW.height / 4.0),
            delta: ScrollDelta::from_offset(Point::new(0.0, by)),
            modifiers: Modifiers::NONE,
            source,
        });
    }

    fn room(&self) -> f32 {
        VIEW.height - *self.ui.state().dock
    }

    fn drawn(&self) -> HashMap<PartId, Rect> {
        self.ui.state().drawn.rects()
    }

    fn read_part(&self) -> Option<(PartId, f32)> {
        let drawn = self.drawn();
        let room = self.room();
        drawn
            .iter()
            .filter(|(id, rect)| id.0 != WAITING && rect.y() < room && rect.max_y() > STILL)
            .min_by(|(_, a), (_, b)| a.y().total_cmp(&b.y()))
            .map(|(id, rect)| (*id, rect.y()))
    }

    fn holds(&self, (name, at): PartId) -> bool {
        self.ui
            .state()
            .lines
            .iter()
            .any(|line| line.name == name && at < line.parts.len())
    }

    fn foot(&self) -> Option<f32> {
        let last = self.ui.state().lines.last().expect("lines").clone();
        self.drawn()
            .get(&(last.name, last.parts.len() - 1))
            .map(Rect::max_y)
    }

    fn end(&self) -> f32 {
        self.room() - PADDING.px()
    }

    fn stands_at_end(&self) -> bool {
        self.foot()
            .is_some_and(|foot| (foot - self.end()).abs() <= STILL)
    }
}

#[derive(Debug)]
struct Script {
    host: Host,
    opening: Vec<Vec<f32>>,
    changes: Vec<(Change, usize)>,
    up: Vec<(f32, usize)>,
    touchpad: bool,
}

fn script(source: &mut Source) -> Script {
    let host = source.pick(&[Host::Collection, Host::Collection, Host::Scrollable]);
    Script {
        host,
        opening: source.vec(20..=120, parts),
        changes: source.vec(1..=14, |source| (change(source), source.int(0..=12usize))),
        up: source.vec(1..=8, |source| {
            (f32::from(source.int(20..=900u16)), source.int(0..=20usize))
        }),
        touchpad: source.bool(),
    }
}

#[test]
fn a_follower_only_ever_moves_toward_the_end() {
    Property::new().cases(96).check(script, |script| {
        let mut session = Session::open(script.host, Place::new(), &script.opening);
        assert!(
            session.stands_at_end(),
            "opened with the foot at {:?}, end {}",
            session.foot(),
            session.end()
        );
        for (step, (change, waited)) in script.changes.iter().enumerate() {
            session.apply(change);
            for frame in 0..=*waited {
                let moves = session.moves();
                if frame == 0 && change.shrinks() {
                    continue;
                }
                for (id, was, is) in moves.into_iter().filter(|(id, ..)| id.0 != WAITING) {
                    assert!(
                        is <= was + STILL,
                        "step {step} {change:?} frame {frame}: {id:?} fell from {was} to {is}"
                    );
                }
            }
        }
        session.settle();
        assert!(
            session.stands_at_end(),
            "rested with the foot at {:?}, end {}",
            session.foot(),
            session.end()
        );
    });
}

#[test]
fn reopening_at_a_kept_place_shows_the_same_content() {
    for height in [300.0, 4000.0] {
        let opening = vec![vec![height]; 30];
        for host in [Host::Collection, Host::Scrollable] {
            let mut session = Session::open(host, Place::new(), &opening);
            session.scroll(-height * 5.5, ScrollSource::Wheel);
            session.settle();
            let read = session.read_part().expect("a part in view");
            let place = session.ui.state().place.clone();

            let reopened = Session::open(host, place, &opening);
            let shown = reopened.read_part().expect("a part in view");
            assert_eq!(shown.0, read.0, "{host:?} reopened at another row");
            assert!(
                (shown.1 - read.1).abs() <= STILL,
                "{host:?} reopened row {:?} at {} instead of {}",
                read.0,
                shown.1,
                read.1
            );
        }
    }
}

#[test]
fn jumping_to_the_end_mid_answer_follows_it_again() {
    let opening: Vec<Vec<f32>> = (0..80)
        .map(|row| vec![30.0 + (row * 97 % 700) as f32])
        .collect();
    for host in [Host::Collection, Host::Scrollable] {
        let mut session = Session::open(host, Place::new(), &opening);
        for _ in 0..12 {
            session.scroll(-600.0, ScrollSource::Wheel);
            session.frame();
        }
        session.settle();
        assert!(!session.stands_at_end(), "{host:?} never left the end");
        session.ui.state().place.end();
        for _ in 0..STREAMED_FRAMES {
            session.apply(&Change::Stream(STREAMED));
            session.frame();
        }
        session.settle();
        assert!(
            session.stands_at_end(),
            "{host:?} rested with the foot at {:?}, end {}",
            session.foot(),
            session.end()
        );
    }
}

#[test]
fn a_reader_goes_only_where_they_scroll() {
    Property::new().cases(96).check(script, |script| {
        let mut session = Session::open(script.host, Place::new(), &script.opening);
        let source = match script.touchpad {
            true => ScrollSource::Continuous(ScrollPhase::Moved),
            false => ScrollSource::Wheel,
        };
        for (by, waited) in &script.up {
            session.scroll(-by, source);
            for _ in 0..=*waited {
                session.rises();
            }
        }
        if script.touchpad {
            session.scroll(0.0, ScrollSource::Continuous(ScrollPhase::Ended));
        }
        for _ in 0..COAST_FRAMES {
            session.rises();
        }
        for (step, (change, waited)) in script.changes.iter().enumerate() {
            let Some((read, was)) = session.read_part() else {
                session.apply(change);
                session.settle();
                continue;
            };
            session.apply(change);
            if !session.holds(read) {
                session.settle();
                continue;
            }
            for frame in 0..=*waited {
                session.frame();
                let is = session.ui.state().drawn.top(read);
                let ends = session
                    .foot()
                    .is_some_and(|foot| foot <= session.end() + STILL);
                if ends || is.is_some_and(|is| (is - was).abs() <= STILL) {
                    continue;
                }
                panic!(
                    "step {step} {change:?} frame {frame}: read {read:?} moved from {was} to {is:?}"
                );
            }
        }
    });
}
