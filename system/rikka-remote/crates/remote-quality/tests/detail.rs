use std::time::{Duration, Instant};

use remote_quality::{Detail, DetailChooser};

const FRAME: Duration = Duration::from_millis(16);

struct Session {
    chooser: DetailChooser,
    now: Instant,
}

impl Session {
    fn new() -> Session {
        let now = Instant::now();
        Session {
            chooser: DetailChooser::new(now),
            now,
        }
    }

    fn moves(&mut self, qp: u8, span: Duration) -> Detail {
        let end = self.now + span;
        while self.now < end {
            self.chooser.coded(qp, self.now);
            self.chooser.detail(self.now);
            self.now += FRAME;
        }
        self.chooser.detail(self.now)
    }

    fn rests(&mut self, span: Duration) -> Detail {
        self.now += span;
        self.chooser.detail(self.now)
    }
}

#[test]
fn only_motion_that_stays_coarse_gives_colour_up() {
    let mut session = Session::new();
    assert_eq!(session.moves(30, Duration::from_secs(20)), Detail::Full);
    for _ in 0..10 {
        assert_eq!(session.moves(44, Duration::from_secs(1)), Detail::Full);
        assert_eq!(session.rests(Duration::from_secs(1)), Detail::Full);
    }
    assert_eq!(
        session.rests(Duration::from_secs(60)),
        Detail::Full,
        "a rest is no motion, however coarse the picture before it was"
    );
    assert_eq!(session.moves(44, Duration::from_secs(5)), Detail::Reduced);
}

#[test]
fn colour_returns_after_calm_and_waits_longer_each_time() {
    let mut session = Session::new();
    let mut waits = Vec::new();
    for _ in 0..3 {
        assert_eq!(session.moves(44, Duration::from_secs(5)), Detail::Reduced);
        let calm = session.now;
        let returns = session.chooser.returns_at().unwrap();
        session.now = returns - Duration::from_millis(1);
        assert_eq!(session.chooser.detail(session.now), Detail::Reduced);
        session.now = returns;
        assert_eq!(session.chooser.detail(session.now), Detail::Full);
        waits.push(returns - calm);
    }
    assert!(waits.is_sorted_by(|earlier, later| earlier.as_secs_f64() * 1.5 < later.as_secs_f64()));
}
