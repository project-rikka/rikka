use std::rc::Rc;
use std::time::{Duration, Instant};

use rikka_renderer::Scene;
use rikka_test_property::{Property, Source};
use rikka_theme::Theme;
use rikka_types::{Modifiers, Point, ScrollDelta, Size};
use rikka_ui::*;
use rikka_widgets::{column, *};

const ROOM: Size = Size::new(600.0, 500.0);
const FRAME: Duration = Duration::from_millis(16);
const HEIGHTS: [f32; 6] = [40.0, 260.0, 90.0, 700.0, 30.0, 150.0];
const OPENING: u64 = 30;
const WAITING: u64 = 5000;
const SAID: u64 = 6000;
const CALLED: u64 = 7000;
const STEP_EVERY: u64 = 23;
const SETTLE_FRAMES: usize = 60;
const STILL: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Line {
    name: u64,
    height: f32,
    live: bool,
}

struct Block {
    height: f32,
}

impl Widget for Block {
    type State = ();

    fn layout(&self) -> Layout {
        Layout::row().size(Length::FILL, Length::px(self.height))
    }
}

#[derive(State)]
struct Talk {
    lines: Tracked<Rc<[Line]>>,
    streamed: Tracked<f32>,
    dock: Tracked<f32>,
    #[untracked]
    streaming: Option<u64>,
    #[untracked]
    place: Place,
}

impl Talk {
    fn height(&self, line: &Line) -> f32 {
        match self.streaming == Some(line.name) {
            true => line.height + *self.streamed,
            false => line.height,
        }
    }
}

fn talk_view(talk: &Talk) -> Element {
    let lines = Rc::clone(&talk.lines);
    let names = Rc::clone(&talk.lines);
    let list = lazy_column(lines.len(), move |slot| {
        let line = lines[slot.index];
        match line.live {
            true => component_with(|talk: &Talk| talk, slot.index, live_block),
            false => Element::new(Block {
                height: line.height,
            }),
        }
    })
    .named(move |index| names[index].name)
    .padding(Space::LOOSE)
    .estimate(Length::px(120.0))
    .follow(true)
    .shows(7u64)
    .place(&talk.place)
    .grow(1.0)
    .fill_width();
    column! {
        jump_to_end(list, &talk.place).grow(1.0).fill_width();
        spacer().height(Length::px(*talk.dock)).fill_width();
    }
    .fill()
    .build()
}

fn live_block(talk: &Talk, index: &usize) -> Element {
    Element::new(Block {
        height: talk.height(&talk.lines[*index]),
    })
}

struct Conversation {
    ui: TypedUi<Talk>,
    scene: Scene,
    now: Instant,
    frames: u64,
    rounds: u64,
    source: Source,
    docks: bool,
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Call,
    Speak,
    Settle,
}

impl Conversation {
    fn open(seed: u64, docks: bool) -> Conversation {
        let mut lines: Vec<Line> = (0..OPENING)
            .map(|name| Line {
                name,
                height: HEIGHTS[name as usize % HEIGHTS.len()],
                live: false,
            })
            .collect();
        lines.extend([
            Line {
                name: SAID,
                height: 40.0,
                live: true,
            },
            Line {
                name: WAITING,
                height: 60.0,
                live: true,
            },
        ]);
        let talk = Talk {
            lines: Tracked::new(lines.into()),
            streamed: Tracked::new(0.0),
            dock: Tracked::new(80.0),
            streaming: Some(SAID),
            place: Place::new(),
        };
        let mut ui = TypedUi::new(talk, talk_view, Theme::dark());
        ui.set_viewport(ROOM, 1.0);
        let mut conversation = Conversation {
            ui,
            scene: Scene::new(),
            now: Instant::now(),
            frames: 0,
            rounds: 0,
            source: Source::from_seed(seed),
            docks,
        };
        for _ in 0..SETTLE_FRAMES {
            conversation.frame();
        }
        conversation
    }

    fn frame(&mut self) {
        self.now += FRAME;
        self.ui
            .render(Rendering::new(&mut self.scene).with_time(self.now));
    }

    fn works(&mut self) {
        self.frames += 1;
        let grown = f32::from(self.source.int(0..24u8));
        self.ui.update(|talk| *talk.streamed += grown);
        if self.frames.is_multiple_of(STEP_EVERY) {
            let step = self.source.pick(&[Step::Call, Step::Speak, Step::Settle]);
            self.step(step);
        }
        if self.docks && self.source.below(40) == 0 {
            let dock = 60.0 + f32::from(self.source.int(0..4u8)) * 30.0;
            self.ui.update(|talk| talk.dock.set(dock));
        }
        self.frame();
    }

    fn step(&mut self, step: Step) {
        let rounds = self.rounds;
        self.rounds += 1;
        self.ui.update(|talk| {
            let mut lines: Vec<Line> = talk.lines.to_vec();
            let streamed = std::mem::take(&mut *talk.streamed);
            if let Some(name) = talk.streaming.take()
                && let Some(line) = lines.iter_mut().find(|line| line.name == name)
            {
                line.height += streamed;
            }
            lines.retain(|line| line.name != WAITING);
            match step {
                Step::Call => lines.push(Line {
                    name: CALLED + rounds,
                    height: 48.0,
                    live: true,
                }),
                Step::Speak => {
                    lines.push(Line {
                        name: SAID + 1 + rounds,
                        height: 30.0,
                        live: true,
                    });
                    talk.streaming = Some(SAID + 1 + rounds);
                }
                Step::Settle => lines.iter_mut().for_each(|line| line.live = false),
            }
            lines.push(Line {
                name: WAITING,
                height: 60.0,
                live: true,
            });
            talk.lines.set(lines.into());
        });
    }

    fn scroll(&mut self, by: f32, source: ScrollSource) {
        self.ui.handle_event(Event::Scroll {
            source,
            position: Point::new(ROOM.width / 2.0, ROOM.height / 4.0),
            delta: ScrollDelta::from_offset(Point::new(0.0, by)),
            modifiers: Modifiers::NONE,
        });
    }

    fn room(&self) -> f32 {
        ROOM.height - *self.ui.state().dock
    }

    fn tops(&self) -> Vec<(Line, f32)> {
        let talk = self.ui.state();
        let stand = talk.place.get();
        let (band, within) = stand.row.expect("a measuring list publishes its row");
        let mut top = -within;
        let mut tops: Vec<(Line, f32)> = talk.lines[band..]
            .iter()
            .map(|line| {
                let at = top;
                top += talk.height(line);
                (*line, at)
            })
            .collect();
        let mut above = -within;
        for line in talk.lines[..band].iter().rev() {
            above -= talk.height(line);
            tops.push((*line, above));
        }
        tops
    }

    fn top(&self, name: u64) -> f32 {
        self.tops()
            .into_iter()
            .find(|(line, _)| line.name == name)
            .map(|(_, top)| top)
            .expect("named line")
    }

    fn ended(&self) -> bool {
        self.ui.state().place.get().ended
    }

    fn in_view(&self) -> u64 {
        let talk = self.ui.state();
        self.tops()
            .into_iter()
            .filter(|(line, top)| {
                line.name != WAITING && *top < self.room() && top + talk.height(line) > 0.0
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(line, _)| line.name)
            .unwrap_or_else(|| panic!("no still line in view: {:?}", self.tops()))
    }
}

#[test]
fn following_conversation_keeps_its_end_in_view() {
    for seed in 0..8 {
        let mut conversation = Conversation::open(seed, seed % 2 == 1);
        for frame in 0..400 {
            conversation.works();
            for _ in 0..SETTLE_FRAMES {
                if conversation.ended() {
                    break;
                }
                conversation.frame();
            }
            assert!(
                conversation.ended(),
                "seed {seed} frame {frame}: let go of the end at {:?}",
                conversation.ui.state().place.get()
            );
        }
    }
}

#[derive(Debug)]
struct Reading {
    seed: u64,
    source: ScrollSource,
    notch: f32,
    notches: usize,
    warmed: usize,
}

fn reading(source: &mut Source) -> Reading {
    Reading {
        seed: source.int(0..=u64::from(u32::MAX)),
        source: source.pick(&[
            ScrollSource::Wheel,
            ScrollSource::Continuous(ScrollPhase::Moved),
        ]),
        notch: f32::from(source.int(1..=200u16)),
        notches: source.int(1..=8usize),
        warmed: source.int(SETTLE_FRAMES..=4 * SETTLE_FRAMES),
    }
}

#[test]
fn reader_scrolled_up_mid_answer_stays_where_they_scrolled() {
    Property::new().cases(48).check(reading, |reading| {
        let mut conversation = Conversation::open(reading.seed, true);
        for _ in 0..reading.warmed {
            conversation.works();
        }
        let watched = conversation.in_view();
        let mut before = conversation.top(watched);
        for notch in 0..reading.notches {
            conversation.scroll(-reading.notch, reading.source);
            conversation.works();
            let top = conversation.top(watched);
            assert!(
                top >= before - STILL,
                "notch {notch}: line {watched} pulled back up from {before} to {top}"
            );
            before = top;
        }
        if let ScrollSource::Continuous(_) = reading.source {
            conversation.scroll(0.0, ScrollSource::Continuous(ScrollPhase::Ended));
        }
        for frame in 0..SETTLE_FRAMES {
            conversation.works();
            let top = conversation.top(watched);
            assert!(
                top >= before - STILL,
                "settling frame {frame}: line {watched} pulled back up from {before} to {top}"
            );
            before = top;
        }
        conversation.docks = false;
        let read_line = conversation.in_view();
        let read = conversation.top(read_line);
        for frame in 0..4 * SETTLE_FRAMES {
            conversation.works();
            let top = conversation.top(read_line);
            assert!(
                (top - read).abs() <= STILL,
                "frame {frame}: line {read_line} moved from {read} to {top} while read"
            );
        }
    });
}
