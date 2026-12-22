use std::time::{Duration, Instant};

use remote_quality::{Coded, Kind, Plan, Planner, Rates, Refinement};

const PIXELS: u32 = 1920 * 1080;
const FRAME: Duration = Duration::from_nanos(16_666_667);
const PEAK: f64 = 2.5;

fn rates(bitrate: u64) -> Rates {
    Rates {
        average_bps: bitrate,
        peak_bps: (bitrate as f64 * PEAK) as u64,
    }
}

struct Scene {
    intra: f64,
    predicted: f64,
    refine: f64,
}

impl Scene {
    fn desktop() -> Scene {
        Scene {
            intra: 1.5,
            predicted: 0.15,
            refine: 0.6,
        }
    }

    fn bytes(&self, kind: Kind, refining_from: Option<u8>, qp: u8) -> usize {
        let step = |qp: u8| (-f64::from(qp) / 6.0).exp2();
        let per_pixel = match (kind, refining_from) {
            (Kind::Intra, _) => self.intra * step(qp),
            (Kind::Predicted, None) => self.predicted * step(qp),
            (Kind::Predicted, Some(from)) => self.refine * (step(qp) - step(from)).max(0.0),
        };
        (per_pixel * f64::from(PIXELS)) as usize
    }
}

struct Session {
    planner: Planner,
    scene: Scene,
    now: Instant,
    frame: u32,
    shown: Option<u8>,
    sent: usize,
}

impl Session {
    fn new(bitrate: u64, scene: Scene) -> Session {
        let now = Instant::now();
        Session {
            planner: Planner::new(PIXELS, rates(bitrate), now),
            scene,
            now,
            frame: 0,
            shown: None,
            sent: 0,
        }
    }

    fn fresh(&mut self, kind: Kind) -> (Plan, usize) {
        let plan = self.planner.fresh(kind, FRAME, self.now);
        let bytes = self.scene.bytes(kind, None, plan.qp);
        self.code(kind, false, plan.qp, bytes);
        (plan, bytes)
    }

    fn code(&mut self, kind: Kind, refinement: bool, qp: u8, bytes: usize) {
        self.planner.coded(
            Coded {
                frame: self.frame,
                kind,
                refinement,
                qp: Some(qp),
                bytes,
            },
            self.now,
        );
        self.shown = match (kind, refinement) {
            (Kind::Intra, _) => Some(qp),
            (Kind::Predicted, true) => self.shown.map(|shown| shown.min(qp)),
            (Kind::Predicted, false) => Some(self.shown.map_or(qp, |shown| shown.max(qp))),
        };
        self.frame += 1;
        self.sent += bytes;
    }

    fn refine(&mut self) -> Refinement {
        let refinement = self.planner.refinement(self.now);
        if let Refinement::Now(plan) = refinement {
            let bytes = self
                .scene
                .bytes(Kind::Predicted, self.shown, plan.qp)
                .max(1);
            self.code(Kind::Predicted, true, plan.qp, bytes);
        }
        refinement
    }

    fn wait(&mut self, span: Duration) {
        self.now += span;
    }
}

#[test]
fn a_still_picture_is_refined_to_the_quality_cap_and_then_left_alone() {
    let mut session = Session::new(50_000_000, Scene::desktop());
    let (intra, _) = session.fresh(Kind::Intra);
    assert!(
        intra.qp >= 22,
        "a fresh picture never goes finer than the cap: {intra:?}"
    );
    let mut steps = 0;
    loop {
        session.wait(Duration::from_millis(50));
        match session.refine() {
            Refinement::Now(plan) => {
                assert!(
                    plan.qp >= 18,
                    "refinement stops at the quality cap: {plan:?}"
                );
                steps += 1;
            }
            Refinement::Later(_) => {}
            Refinement::Done => break,
        }
        assert!(steps < 10, "refinement settles");
    }
    assert_eq!(session.shown, Some(18));
    assert_eq!(session.planner.refinement(session.now), Refinement::Done);
}

#[test]
fn steady_motion_stays_within_the_bitrate() {
    let bitrate = 5_000_000;
    let mut session = Session::new(
        bitrate,
        Scene {
            predicted: 0.6,
            ..Scene::desktop()
        },
    );
    session.fresh(Kind::Intra);
    for _ in 0..60 {
        session.wait(FRAME);
        session.fresh(Kind::Predicted);
    }
    session.sent = 0;
    let frames = 180;
    for _ in 0..frames {
        session.wait(FRAME);
        session.fresh(Kind::Predicted);
    }
    let seconds = FRAME.as_secs_f64() * f64::from(frames);
    let rate = session.sent as f64 * 8.0 / seconds;
    assert!(
        rate <= bitrate as f64 * 1.05,
        "{rate:.0} bit/s against {bitrate}"
    );
    assert!(
        rate >= bitrate as f64 * 0.5,
        "the budget is used: {rate:.0} bit/s against {bitrate}"
    );
}

#[test]
fn an_intra_picture_borrows_a_bounded_burst() {
    let bitrate = 8_000_000;
    let mut session = Session::new(bitrate, Scene::desktop());
    let plan = session.planner.fresh(Kind::Intra, FRAME, session.now);
    let bytes_per_second = bitrate as f64 / 8.0;
    let deepest = bytes_per_second * PEAK * 0.05;
    assert!(plan.limit as f64 <= deepest, "{plan:?}");
    assert!(plan.limit > 0);
}

#[test]
fn a_picture_after_a_rest_leaves_before_the_next_one_is_due() {
    let bitrate = 40_000_000;
    let mut session = Session::new(
        bitrate,
        Scene {
            predicted: 3.0,
            ..Scene::desktop()
        },
    );
    session.fresh(Kind::Intra);
    session.wait(Duration::from_secs(2));
    let plan = session.planner.fresh(Kind::Predicted, FRAME, session.now);
    let leaves_in = plan.limit as f64 * 8.0 / (bitrate as f64 * PEAK);
    assert!(
        leaves_in <= FRAME.as_secs_f64() * 1.001,
        "{plan:?} takes {leaves_in} s to send"
    );
}

#[test]
fn an_oversized_picture_makes_the_next_ones_coarser() {
    let mut session = Session::new(5_000_000, Scene::desktop());
    session.fresh(Kind::Intra);
    session.wait(Duration::from_millis(200));
    let before = session.planner.fresh(Kind::Predicted, FRAME, session.now);
    session.code(Kind::Predicted, false, before.qp, 1_000_000);
    session.wait(FRAME);
    let after = session.planner.fresh(Kind::Predicted, FRAME, session.now);
    assert!(after.qp > before.qp, "{before:?} then {after:?}");
}

#[test]
fn a_short_budget_postpones_refinement() {
    let mut session = Session::new(1_000_000, Scene::desktop());
    session.fresh(Kind::Intra);
    match session.planner.refinement(session.now) {
        Refinement::Later(at) => assert!(at > session.now),
        other => panic!("refined straight after an expensive picture: {other:?}"),
    }
}

#[test]
fn a_refinement_larger_than_the_whole_budget_waits_long() {
    let mut session = Session::new(500_000, Scene::desktop());
    session.code(Kind::Intra, false, 22, 0);
    session.wait(Duration::from_secs(2));
    match session.planner.refinement(session.now) {
        Refinement::Later(at) => assert!(at >= session.now + Duration::from_secs(1)),
        other => panic!("an unaffordable refinement was not put off: {other:?}"),
    }
}

#[test]
fn rewinding_restores_what_the_viewer_shows() {
    let mut session = Session::new(50_000_000, Scene::desktop());
    session.planner.coded(
        Coded {
            frame: 0,
            kind: Kind::Intra,
            refinement: false,
            qp: Some(30),
            bytes: 100_000,
        },
        session.now,
    );
    session.planner.coded(
        Coded {
            frame: 1,
            kind: Kind::Predicted,
            refinement: true,
            qp: Some(18),
            bytes: 100_000,
        },
        session.now,
    );
    assert_eq!(session.planner.refinement(session.now), Refinement::Done);
    session.planner.rewind(Some(0));
    session.wait(Duration::from_millis(200));
    assert!(matches!(
        session.planner.refinement(session.now),
        Refinement::Now(_)
    ));
    session.planner.rewind(None);
    assert_eq!(session.planner.refinement(session.now), Refinement::Done);
}
