use std::collections::VecDeque;
use std::time::{Duration, Instant};

use rikka_rate_control::{Acknowledgement, Arrival, Congestion, Limits, Sent};

const PACKET: usize = 1200;
const FEEDBACK_EVERY: Duration = Duration::from_millis(25);
const PROPAGATION: Duration = Duration::from_millis(15);
const STEP: Duration = Duration::from_micros(250);

struct Receiver {
    epoch: Instant,
    next_base: u32,
    highest: Option<u32>,
    arrivals: Vec<Arrival>,
}

impl Receiver {
    fn received(&mut self, seq: u32, at: Instant) {
        let at_us = at.duration_since(self.epoch).as_micros() as u32;
        self.arrivals.push(Arrival { seq, at_us });
        self.highest = Some(self.highest.map_or(seq, |highest| highest.max(seq)));
    }

    fn acknowledge(&mut self) -> Option<Acknowledgement<Vec<Arrival>>> {
        let highest = self.highest.filter(|highest| *highest >= self.next_base)?;
        let acknowledgement = Acknowledgement {
            base_seq: self.next_base,
            count: (highest - self.next_base + 1) as u16,
            arrivals: std::mem::take(&mut self.arrivals),
        };
        self.next_base = highest + 1;
        Some(acknowledgement)
    }
}

struct Path {
    capacity_bps: f64,
    busy_until: Instant,
    loss_every: Option<u32>,
    sent: u32,
}

impl Path {
    fn carry(&mut self, at: Instant) -> Option<Instant> {
        self.sent += 1;
        if self
            .loss_every
            .is_some_and(|every| self.sent.is_multiple_of(every))
        {
            return None;
        }
        let start = self.busy_until.max(at);
        self.busy_until = start + Duration::from_secs_f64(PACKET as f64 * 8.0 / self.capacity_bps);
        Some(self.busy_until + PROPAGATION)
    }
}

struct Run {
    congestion: Congestion,
    receiver: Receiver,
    path: Path,
    now: Instant,
    seq: u32,
    next_send: Instant,
    next_feedback: Instant,
    arrivals: VecDeque<(Instant, u32)>,
    probe: Option<(u32, usize, Duration)>,
    probes: u32,
    demand_bps: Option<f64>,
}

impl Run {
    fn new(capacity_bps: f64, loss_every: Option<u32>) -> Run {
        let now = Instant::now();
        Run {
            congestion: Congestion::new(Limits {
                lowest_bps: 500_000,
                start_bps: 4_000_000,
                highest_bps: 200_000_000,
            }),
            receiver: Receiver {
                epoch: now,
                next_base: 0,
                highest: None,
                arrivals: Vec::new(),
            },
            path: Path {
                capacity_bps,
                busy_until: now,
                loss_every,
                sent: 0,
            },
            now,
            seq: 0,
            next_send: now,
            next_feedback: now + FEEDBACK_EVERY,
            arrivals: VecDeque::new(),
            probe: None,
            probes: 0,
            demand_bps: None,
        }
    }

    fn capped(capacity_bps: f64, highest_bps: u64, ceiling_bps: u64) -> Run {
        let mut congestion = Congestion::new(Limits {
            lowest_bps: 500_000,
            start_bps: 4_000_000,
            highest_bps,
        });
        congestion.seek_capacity(ceiling_bps);
        Run {
            congestion,
            ..Run::new(capacity_bps, None)
        }
    }

    fn capacity_mbps(&self) -> f64 {
        self.congestion.capacity_bps() as f64 / 1e6
    }

    fn send(&mut self, probe: Option<u32>) {
        let seq = self.seq;
        self.seq += 1;
        self.congestion.sent(Sent {
            seq,
            at: self.now,
            bytes: PACKET,
            probe,
        });
        if let Some(arrival) = self.path.carry(self.now) {
            self.arrivals.push_back((arrival, seq));
        }
    }

    fn run_for(&mut self, duration: Duration) {
        let end = self.now + duration;
        while self.now < end {
            if self.probe.is_none()
                && let Some(cluster) = self.congestion.probe(self.now, PACKET)
            {
                let gap = Duration::from_secs_f64(PACKET as f64 * 8.0 / cluster.rate_bps as f64);
                self.probe = Some((cluster.id, cluster.packets, gap));
                self.probes += 1;
            }
            if let Some((id, left, gap)) = self.probe {
                self.send(Some(id));
                self.probe = (left > 1).then_some((id, left - 1, gap));
                self.now += gap;
                continue;
            }
            while self.now >= self.next_send {
                self.send(None);
                let target = self.congestion.target_bps() as f64;
                let rate = self.demand_bps.map_or(target, |demand| demand.min(target));
                self.next_send += Duration::from_secs_f64(PACKET as f64 * 8.0 / rate);
            }
            while self.arrivals.front().is_some_and(|(at, _)| *at <= self.now) {
                let (at, seq) = self.arrivals.pop_front().unwrap();
                self.receiver.received(seq, at);
            }
            if self.now >= self.next_feedback {
                self.next_feedback += FEEDBACK_EVERY;
                if let Some(acknowledgement) = self.receiver.acknowledge() {
                    self.congestion
                        .feedback(acknowledgement, self.now, PROPAGATION * 2);
                }
            }
            self.now += STEP;
        }
    }

    fn target_mbps(&self) -> f64 {
        self.congestion.target_bps() as f64 / 1e6
    }
}

#[test]
fn the_estimate_climbs_to_a_free_link_and_stays_under_it() {
    let mut run = Run::new(30e6, None);
    run.run_for(Duration::from_secs(15));
    let target = run.target_mbps();
    assert!(
        (18.0..=34.0).contains(&target),
        "settled at {target} Mbit/s on a 30 Mbit/s link"
    );
}

#[test]
fn the_estimate_follows_a_narrowing_link_down() {
    let mut run = Run::new(30e6, None);
    run.run_for(Duration::from_secs(10));
    run.path.capacity_bps = 6e6;
    run.run_for(Duration::from_secs(3));
    let target = run.target_mbps();
    assert!(target <= 6.6, "still {target} Mbit/s on a 6 Mbit/s link");
    assert!(target >= 2.0, "fell to {target} Mbit/s on a 6 Mbit/s link");
}

#[test]
fn a_hiccup_while_idle_is_forgotten_once_the_picture_moves() {
    let mut run = Run::new(30e6, None);
    run.run_for(Duration::from_secs(10));
    let busy = run.target_mbps();
    run.demand_bps = Some(400e3);
    run.run_for(Duration::from_secs(3));
    run.path.capacity_bps = 300e3;
    run.run_for(Duration::from_millis(600));
    run.path.capacity_bps = 30e6;
    run.run_for(Duration::from_secs(2));
    run.demand_bps = None;
    run.run_for(Duration::from_secs(1));
    let target = run.target_mbps();
    assert!(
        target >= busy * 0.6,
        "{target} Mbit/s one second after an idle hiccup, {busy} Mbit/s before"
    );
}

#[test]
fn a_link_that_narrowed_while_idle_is_respected_once_busy() {
    let mut run = Run::new(30e6, None);
    run.run_for(Duration::from_secs(10));
    run.demand_bps = Some(400e3);
    run.run_for(Duration::from_secs(2));
    run.path.capacity_bps = 6e6;
    run.run_for(Duration::from_secs(3));
    run.demand_bps = None;
    run.run_for(Duration::from_secs(3));
    let target = run.target_mbps();
    assert!(target <= 6.6, "still {target} Mbit/s on a 6 Mbit/s link");
    assert!(target >= 2.0, "fell to {target} Mbit/s on a 6 Mbit/s link");
}

#[test]
fn capacity_beyond_the_highest_target_is_found_and_forgotten_when_it_goes() {
    let mut run = Run::capped(400e6, 20_000_000, 80_000_000);
    run.run_for(Duration::from_secs(5));
    assert!(run.target_mbps() <= 20.0);
    assert!(
        run.capacity_mbps() >= 50.0,
        "found only {} Mbit/s",
        run.capacity_mbps()
    );
    run.path.capacity_bps = 10e6;
    run.run_for(Duration::from_secs(3));
    assert!(
        run.capacity_mbps() <= 12.0,
        "still {} Mbit/s on a 10 Mbit/s link",
        run.capacity_mbps()
    );
}

#[test]
fn a_busy_stream_finds_a_link_that_widened() {
    let mut run = Run::capped(8e6, 60_000_000, 120_000_000);
    run.run_for(Duration::from_secs(10));
    assert!(run.target_mbps() <= 9.0);
    run.path.capacity_bps = 400e6;
    run.run_for(Duration::from_secs(12));
    assert!(
        run.target_mbps() >= 40.0,
        "only {} Mbit/s after the link widened",
        run.target_mbps()
    );
}

#[test]
fn a_link_without_headroom_is_probed_ever_less_often() {
    let mut run = Run::capped(30e6, 20_000_000, 80_000_000);
    run.run_for(Duration::from_secs(60));
    let settled = run.probes;
    run.run_for(Duration::from_secs(60));
    let later = run.probes - settled;
    assert!(later <= 4, "{later} probes in a minute of a full link");
    assert!(run.target_mbps() >= 14.0);
}

#[test]
fn heavy_loss_lowers_the_estimate() {
    let mut run = Run::new(20e6, None);
    run.run_for(Duration::from_secs(8));
    let before = run.target_mbps();
    run.path.loss_every = Some(4);
    run.run_for(Duration::from_secs(3));
    let after = run.target_mbps();
    assert!(
        after < before * 0.6,
        "25% loss kept {after} of {before} Mbit/s"
    );
    assert!(run.congestion.loss() > 0.15);
}
