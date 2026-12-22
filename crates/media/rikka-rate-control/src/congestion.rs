use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::acked::Acked;
use crate::aimd::Aimd;
use crate::alr::Alr;
use crate::headroom::Headroom;
use crate::history::{Acknowledgement, Arrival, History, Sent};
use crate::inter_arrival::InterArrival;
use crate::limits::Limits;
use crate::loss::{LOW_LOSS, LossBased};
use crate::probe::{LEAST_PROBE_PACKETS, ProbeCluster, ProbeResults};
use crate::trendline::{Trendline, Usage};

const FIRST_PROBE: f64 = 3.0;
const NEXT_PROBE: f64 = 2.0;
const PROBE_SUCCESS: f64 = 0.7;
const PROBE_PATIENCE: Duration = Duration::from_secs(1);
const PROBE_SPAN: Duration = Duration::from_millis(15);
const MOST_PROBE_PACKETS: usize = 100;
const LIMITED_FOR: Duration = Duration::from_secs(1);
const PROBE_EVERY: Duration = Duration::from_secs(5);
const SENT_WINDOW: Duration = Duration::from_millis(500);
const PEAK_SPAN: Duration = Duration::from_secs(5);
const LARGE_DROP: f64 = 0.66;
const RECOVERY_SHARE: f64 = 0.85;
const DROP_MEMORY: Duration = Duration::from_secs(30);
const RECENTLY_LIMITED: Duration = Duration::from_secs(3);
const DROP_PROBE_EVERY: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Update {
    pub target_bps: u64,
    pub acked_bps: Option<u64>,
    pub loss: f64,
    pub usage: Usage,
}

#[derive(Clone, Copy, Debug)]
enum Planner {
    Start,
    Waiting { rate: f64, since: Instant },
    Next { rate: f64 },
    Idle { last: Option<Instant> },
}

#[derive(Clone, Copy, Debug)]
struct Mark {
    rate: f64,
    at: Instant,
}

#[derive(Debug)]
pub struct Congestion {
    limits: Limits,
    history: History,
    arrivals: InterArrival,
    trendline: Trendline,
    aimd: Aimd,
    loss: LossBased,
    acked: Acked,
    probes: ProbeResults,
    planner: Planner,
    next_probe: u32,
    sent: VecDeque<(Instant, usize)>,
    sent_bytes: usize,
    alr: Alr,
    peak: Option<Mark>,
    dropped_from: Option<Mark>,
    drop_probed: Option<Instant>,
    requested: Option<f64>,
    headroom: Headroom,
    usage: Usage,
    target: f64,
}

impl Congestion {
    #[must_use]
    pub fn new(limits: Limits) -> Congestion {
        let rates = limits.rates();
        Congestion {
            limits,
            history: History::new(),
            arrivals: InterArrival::default(),
            trendline: Trendline::default(),
            aimd: Aimd::new(rates.start, rates.lowest, rates.highest),
            loss: LossBased::new(limits),
            acked: Acked::default(),
            probes: ProbeResults::default(),
            planner: Planner::Start,
            next_probe: 0,
            sent: VecDeque::new(),
            sent_bytes: 0,
            alr: Alr::default(),
            peak: None,
            dropped_from: None,
            drop_probed: None,
            requested: None,
            headroom: Headroom::default(),
            usage: Usage::Normal,
            target: rates.start,
        }
    }

    /// Lets probes look for capacity up to `ceiling_bps`, beyond the highest target.
    ///
    /// The target stays within its limits; [`Congestion::capacity_bps`] tells how fast a
    /// single frame may leave.
    pub fn seek_capacity(&mut self, ceiling_bps: u64) {
        self.headroom.set_ceiling(ceiling_bps as f64);
    }

    /// The fastest rate the path recently proved to carry, at least the target.
    #[must_use]
    pub fn capacity_bps(&self) -> u64 {
        self.headroom.proven().max(self.target) as u64
    }

    pub fn set_limits(&mut self, limits: Limits) {
        self.limits = limits;
        let rates = limits.rates();
        self.aimd.set_limits(rates.lowest, rates.highest);
        self.loss.set_limits(limits);
        self.target = self.aimd.rate().min(self.loss.rate());
        self.peak = None;
        self.dropped_from = None;
    }

    #[must_use]
    pub fn target_bps(&self) -> u64 {
        self.target as u64
    }

    #[must_use]
    pub fn loss(&self) -> f64 {
        self.loss.loss()
    }

    pub fn sent(&mut self, packet: Sent) {
        self.history.sent(packet);
        if packet.probe.is_none() {
            self.sent.push_back((packet.at, packet.bytes));
            self.sent_bytes += packet.bytes;
        }
        while let Some((at, bytes)) = self.sent.front().copied()
            && packet.at.saturating_duration_since(at) > SENT_WINDOW
        {
            self.sent.pop_front();
            self.sent_bytes -= bytes;
        }
    }

    pub fn feedback<I>(
        &mut self,
        acknowledgement: Acknowledgement<I>,
        now: Instant,
        rtt: Duration,
    ) -> Update
    where
        I: IntoIterator<Item = Arrival>,
    {
        self.observe_demand(now);
        let results = self.history.acknowledge(acknowledgement);
        for result in &results {
            let Some(arrival) = result.arrival_us else {
                continue;
            };
            self.acked.add(arrival, result.sent.bytes);
            if let Some(delta) = self.arrivals.add(result.sent.at, arrival) {
                self.usage = self.trendline.update(delta);
            }
        }
        let acked = self.acked.rate();
        let delay = self
            .aimd
            .update(self.usage, acked, self.alr.is_limited(), now, rtt);
        let loss = self.loss.update(
            results.iter().map(|result| result.arrival_us.is_none()),
            acked,
            now,
            rtt,
        );
        self.target = delay.min(loss);
        if self.usage == Usage::Over || self.loss.loss() >= LOW_LOSS {
            self.headroom.congested(now);
        }
        if let Some(probed) = self.probes.add(&results) {
            self.probed(probed, now);
        }
        self.watch_drops(now);
        Update {
            target_bps: self.target as u64,
            acked_bps: acked.map(|rate| rate as u64),
            loss: self.loss.loss(),
            usage: self.usage,
        }
    }

    pub fn probe(&mut self, now: Instant, packet_bytes: usize) -> Option<ProbeCluster> {
        self.observe_demand(now);
        let rates = self.limits.rates();
        if let Planner::Waiting { since, .. } = self.planner {
            if now.saturating_duration_since(since) <= PROBE_PATIENCE {
                return None;
            }
            self.planner = Planner::Idle { last: Some(since) };
            self.headroom.fail(now);
        }
        let rate = match (self.requested.take(), self.planner) {
            (Some(rate), _) => rate,
            (None, Planner::Start) => FIRST_PROBE * rates.start,
            (None, Planner::Next { rate }) => rate,
            (None, Planner::Waiting { .. }) => return None,
            (None, Planner::Idle { last }) => {
                let due =
                    last.is_none_or(|last| now.saturating_duration_since(last) >= PROBE_EVERY);
                let quiet = self.alr.limited_for(now) >= LIMITED_FOR;
                match due && quiet && self.target < rates.highest {
                    true => NEXT_PROBE * self.target,
                    false => self.headroom.wants(self.target, now)?,
                }
            }
        };
        let rate = rate.min(rates.highest.max(self.headroom.ceiling()));
        if rate <= self.target {
            self.planner = Planner::Idle { last: Some(now) };
            return None;
        }
        self.planner = Planner::Waiting { rate, since: now };
        let bits = (packet_bytes.max(1) * 8) as f64;
        let packets = ((rate * PROBE_SPAN.as_secs_f64() / bits).ceil() as usize)
            .clamp(LEAST_PROBE_PACKETS, MOST_PROBE_PACKETS);
        self.next_probe = self.next_probe.wrapping_add(1);
        let cluster = ProbeCluster {
            id: self.next_probe,
            rate_bps: rate as u64,
            packets,
        };
        self.probes.planned(cluster);
        Some(cluster)
    }

    fn observe_demand(&mut self, now: Instant) {
        let sending = self.sending_rate(now);
        if self.alr.leaves(sending, self.target, now) {
            self.recover_after_limit(now);
        }
    }

    fn recover_after_limit(&mut self, now: Instant) {
        let Some(dropped) = self.dropped_from else {
            return;
        };
        if now.saturating_duration_since(dropped.at) <= DROP_MEMORY
            && self.target < LARGE_DROP * dropped.rate
        {
            self.request(RECOVERY_SHARE * dropped.rate, now);
        }
    }

    fn watch_drops(&mut self, now: Instant) {
        let peak = match self.peak {
            Some(peak)
                if peak.rate > self.target
                    && now.saturating_duration_since(peak.at) <= PEAK_SPAN =>
            {
                peak
            }
            _ => Mark {
                rate: self.target,
                at: now,
            },
        };
        self.peak = Some(peak);
        if self.target < LARGE_DROP * peak.rate
            && self
                .dropped_from
                .is_none_or(|dropped| dropped.rate < peak.rate)
        {
            self.dropped_from = Some(Mark {
                rate: peak.rate,
                at: now,
            });
        }
        let Some(dropped) = self.dropped_from else {
            return;
        };
        if self.target >= RECOVERY_SHARE * dropped.rate
            || now.saturating_duration_since(dropped.at) > DROP_MEMORY
        {
            self.dropped_from = None;
            return;
        }
        let rested = self
            .drop_probed
            .is_none_or(|probed| now.saturating_duration_since(probed) >= DROP_PROBE_EVERY);
        if rested && self.alr.recently(now, RECENTLY_LIMITED) {
            self.request(RECOVERY_SHARE * dropped.rate, now);
        }
    }

    fn request(&mut self, rate: f64, now: Instant) {
        self.requested = Some(self.requested.map_or(rate, |known| known.max(rate)));
        self.drop_probed = Some(now);
    }

    fn probed(&mut self, estimate: f64, now: Instant) {
        if estimate > self.target {
            self.aimd.raise_to(estimate);
            self.loss.raise(estimate);
            self.target = self.aimd.rate().min(self.loss.rate());
        }
        self.headroom.probed(estimate, now);
        let highest = self.limits.rates().highest.max(self.headroom.ceiling());
        self.planner = match self.planner {
            Planner::Waiting { rate, .. } if estimate >= PROBE_SUCCESS * rate && rate < highest => {
                Planner::Next {
                    rate: NEXT_PROBE * estimate,
                }
            }
            _ => Planner::Idle { last: Some(now) },
        };
    }

    fn sending_rate(&self, now: Instant) -> f64 {
        let Some((first, _)) = self.sent.front() else {
            return 0.0;
        };
        let span = now.saturating_duration_since(*first).max(SENT_WINDOW / 4);
        self.sent_bytes as f64 * 8.0 / span.as_secs_f64()
    }
}
