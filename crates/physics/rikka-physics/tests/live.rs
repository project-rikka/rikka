use std::cell::RefCell;
use std::sync::Arc;

use rikka_model_core::Instance;
use rikka_physics::{LiveCloth, LiveInputs, LivePose, MOST_TICKS, Pace, Step, Tick, Ticker};
use rikka_physics_cloth::Cloth;
use rikka_test_property::{Property, Source, StateMachine};

const RATE: f32 = 60.0;
const INTERVAL: f64 = 1.0 / RATE as f64;
const MOST_STEPS: usize = MOST_TICKS;
const POSED_WITHIN: f64 = 2.0e-4;

struct Recording<'a> {
    instance: &'a Instance,
    asked: Vec<f32>,
}

impl LivePose for Recording<'_> {
    fn pose(&mut self, tick: Tick) -> LiveInputs<'_> {
        self.asked.push(tick.time);
        LiveInputs::new().figure(0, self.instance)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Operation {
    Start(f32),
    Play(f32),
    Jitter(f32),
    Leap(f32),
    Rewind(f32),
    Settle { idle: f32 },
    Restart,
}

struct Timeline<'a> {
    live: &'a RefCell<LiveCloth>,
    ticker: Ticker,
    pose: &'a RefCell<Recording<'a>>,
    followed: Option<f32>,
    owed: f64,
    steps: u64,
    posed: Option<f32>,
}

fn whole_steps_then(owed: f64, source: &mut Source) -> f64 {
    let wanted = source.int(0..=MOST_STEPS + 1) as f64 + source.float(0.1..=0.9);
    let owed = owed / INTERVAL;
    match wanted < owed {
        true => wanted + 1.0 - owed,
        false => wanted - owed,
    }
}

impl Timeline<'_> {
    fn expected(&self, operation: Operation, time: f32, pace: Pace) -> Option<Step> {
        let followed = self.followed?;
        match (operation, pace) {
            (Operation::Play(_), _) => Some(Step::Advance(time - followed)),
            (Operation::Jitter(_), _) => Some(Step::Advance(0.0)),
            (Operation::Settle { idle }, _) => Some(Step::Advance(idle)),
            _ => None,
        }
    }

    fn ticks(&mut self, time: f32, delta: f32, pace: Pace) -> Vec<f64> {
        let shown_tick = f64::from(self.followed.unwrap_or(time)) - self.owed;
        self.owed += f64::from(delta);
        let due = (self.owed / INTERVAL).floor() as usize;
        let ticks: Vec<f64> = match due > MOST_STEPS {
            true => {
                self.owed = 0.0;
                (0..MOST_STEPS)
                    .map(|later| f64::from(time) - (MOST_STEPS - 1 - later) as f64 * INTERVAL)
                    .collect()
            }
            false => {
                self.owed -= due as f64 * INTERVAL;
                (1..=due)
                    .map(|tick| shown_tick + tick as f64 * INTERVAL)
                    .collect()
            }
        };
        match pace {
            Pace::Playing => ticks,
            Pace::Stopped { .. } => vec![f64::from(time); ticks.len()],
        }
    }
}

impl StateMachine for Timeline<'_> {
    type Operation = Operation;

    fn operation(&self, source: &mut Source) -> Operation {
        let Some(followed) = self.followed else {
            return Operation::Start(source.float(0.0..=10.0));
        };
        match source.int(0..=9) {
            0..=3 => {
                let frames = whole_steps_then(self.owed, source);
                Operation::Play(followed + (frames * INTERVAL) as f32)
            }
            4 => Operation::Jitter(followed - source.float(0.01..=0.2)),
            5 => Operation::Leap(followed + source.float(1.5..=4.0)),
            6 => Operation::Rewind(followed - source.float(0.4..=3.0)),
            7 | 8 => Operation::Settle {
                idle: (whole_steps_then(self.owed, source) * INTERVAL) as f32,
            },
            _ => Operation::Restart,
        }
    }

    fn apply(&mut self, operation: &Operation) {
        let operation = *operation;
        let (time, pace) = match operation {
            Operation::Restart => {
                self.ticker.restart();
                self.followed = None;
                self.posed = None;
                return;
            }
            Operation::Settle { idle } => (
                self.followed.expect("settling follows a shown time"),
                Pace::Stopped { idle },
            ),
            Operation::Start(time)
            | Operation::Play(time)
            | Operation::Jitter(time)
            | Operation::Leap(time)
            | Operation::Rewind(time) => (time, Pace::Playing),
        };
        let expected = self.expected(operation, time, pace);
        let mut live = self.live.borrow_mut();
        let ticks = self.ticker.follow(time, pace);
        live.run(&ticks, &mut *self.pose.borrow_mut())
            .expect("a followed frame");
        let step = ticks.step();
        let asked = std::mem::take(&mut self.pose.borrow_mut().asked);
        let ticks = match expected {
            None => {
                assert_eq!(step, Step::Seek, "{operation:?} starts over");
                self.owed = 0.0;
                self.steps = 0;
                vec![f64::from(time)]
            }
            Some(expected) => {
                assert_eq!(step, expected, "{operation:?}");
                let Step::Advance(delta) = expected else {
                    unreachable!("a followed time advances");
                };
                self.ticks(time, delta, pace)
            }
        };
        assert!(
            asked.len() == ticks.len()
                && asked
                    .iter()
                    .zip(&ticks)
                    .all(|(asked, tick)| (f64::from(*asked) - tick).abs() < POSED_WITHIN),
            "{operation:?} poses each fixed step once at its own time: asked {asked:?}, ticks {ticks:?}"
        );
        self.steps += ticks.len() as u64;
        assert_eq!(live.steps(), self.steps, "{operation:?}");
        if let Some(last) = asked.last() {
            self.posed = Some(*last);
        }
        assert_eq!(self.ticker.posed(), self.posed, "{operation:?}");
        self.followed = Some(time);
    }
}

#[test]
fn live_cloth_poses_every_fixed_step_once_and_seeks_on_jumps() {
    let compute = crate::support::compute();
    let curtain = crate::support::curtain(6, 6, 0.04, 0.6);
    let instance = Instance::new(Arc::clone(&curtain.model));
    let live = LiveCloth::new(&compute, Cloth::builder().rate(RATE)).expect("a live cloth");
    let live = RefCell::new(live);
    live.borrow_mut()
        .add_figure(0, Arc::clone(&curtain.asset))
        .expect("curtain has cloth");
    let pose = RefCell::new(Recording {
        instance: &instance,
        asked: Vec::new(),
    });
    Property::new()
        .cases(12)
        .steps(1..=24)
        .check_machine(|| Timeline {
            live: &live,
            ticker: Ticker::new(RATE),
            pose: &pose,
            followed: None,
            owed: 0.0,
            steps: 0,
            posed: None,
        });
    let mut live = live.into_inner();
    assert!(live.has_figure(0) && !live.has_figure(1));
    live.remove_figure(0).expect("curtain cloth removed");
    assert!(live.is_empty());
}

#[test]
fn read_drapes_give_the_drawn_vertices() {
    let compute = crate::support::compute();
    let curtain = crate::support::curtain(6, 6, 0.04, 0.6);
    let instance = Instance::new(Arc::clone(&curtain.model));
    let mut live = LiveCloth::new(&compute, Cloth::builder().rate(RATE)).expect("a live cloth");
    live.add_figure(0, Arc::clone(&curtain.asset))
        .expect("curtain has cloth");
    let mut ticker = Ticker::new(RATE);
    let mut pose = Recording {
        instance: &instance,
        asked: Vec::new(),
    };
    for frame in 0..30 {
        let ticks = ticker.follow(frame as f32 / RATE, Pace::Playing);
        live.run(&ticks, &mut pose).expect("a step");
    }
    let drapes = live.read_drapes(0).expect("drapes");
    assert!(live.read_drapes(1).expect("no figure").is_empty());
    let positions = live
        .positions(&[0])
        .expect("positions")
        .remove(0)
        .expect("particles");
    let expected = curtain.asset.pieces[0].drape(&positions);
    assert_eq!(drapes.len(), 1);
    let (node, vertices) = &drapes[0];
    assert_eq!(*node, curtain.model.roots[0]);
    assert_eq!(vertices.len(), expected.len());
    for (read, cpu) in vertices.iter().zip(&expected) {
        assert_eq!(read.blend, 1.0);
        assert!(
            read.position.distance(cpu.position) < 1.0e-4,
            "{read:?} differs from {cpu:?}"
        );
        assert!(read.normal.distance(cpu.normal) < 1.0e-3);
    }
}
