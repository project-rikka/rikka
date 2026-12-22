use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use rikka_ffmpeg::avutil::{self, AVRational};
use rikka_ffmpeg::{Interrupt, Packet};
use rikka_sync::{Condvar, Mutex, MutexGuard};
use rikka_worker::Stop;

use crate::demux::Demuxer;
use crate::error::{Error, Result};
use crate::reaper::{self, Reaped};

const READER: &str = "rikka-video-read";
const PACKET_OVERHEAD: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reach {
    pub ahead: Duration,
    pub ahead_bytes: usize,
    pub behind: Duration,
    pub behind_bytes: usize,
}

impl Reach {
    pub const LOCAL: Reach = Reach {
        ahead: Duration::from_secs(2),
        ahead_bytes: 32 << 20,
        behind: Duration::ZERO,
        behind_bytes: 0,
    };

    pub const REMOTE: Reach = Reach {
        ahead: Duration::from_secs(30),
        ahead_bytes: 96 << 20,
        behind: Duration::from_secs(60),
        behind_bytes: 64 << 20,
    };
}

#[derive(Debug)]
pub enum Read {
    Packet,
    End,
    Superseded,
}

pub struct Readahead {
    shared: Arc<Shared>,
    _reader: Reaped<Closing>,
}

struct Shared {
    queue: Mutex<Queue>,
    changed: Condvar,
    interrupt: Interrupt,
    time_base: AVRational,
    reach: Reach,
}

struct Closing(Arc<Shared>);

impl Stop for Closing {
    fn stop(&self) {
        self.0.lock().closed = true;
        self.0.changed.notify_all();
        self.0.interrupt.interrupt();
    }
}

#[derive(Default)]
struct Queue {
    packets: VecDeque<Held>,
    cursor: usize,
    ahead_bytes: usize,
    behind_bytes: usize,
    serial: u64,
    epoch: u64,
    seek: Option<i64>,
    end: Option<End>,
    closed: bool,
}

struct Held {
    packet: Packet,
    at_us: Option<i64>,
    pts_us: Option<i64>,
    key: bool,
    bytes: usize,
}

enum End {
    Finished,
    Failed(String),
}

enum Action {
    Seek { target_us: i64, epoch: u64 },
    Read { epoch: u64 },
}

impl Readahead {
    pub fn start(demuxer: Demuxer, interrupt: Interrupt, reach: Reach) -> Result<Readahead> {
        let shared = Arc::new(Shared {
            queue: Mutex::new(Queue::default()),
            changed: Condvar::new(),
            interrupt,
            time_base: demuxer.time_base(),
            reach,
        });
        let reading = Arc::clone(&shared);
        let reader = reaper::spawn(READER, Closing(Arc::clone(&shared)), move || {
            reading.run(demuxer);
        })?;
        Ok(Readahead {
            shared,
            _reader: reader,
        })
    }

    #[must_use]
    pub fn serial(&self) -> u64 {
        self.shared.lock().serial
    }

    #[must_use]
    pub fn time_base(&self) -> AVRational {
        self.shared.time_base
    }

    pub fn read(&self, serial: u64, packet: &mut Packet) -> Result<Read> {
        let shared = &self.shared;
        let mut queue = shared.lock();
        loop {
            if queue.closed {
                return Err(Error::Worker("the video reader closed".into()));
            }
            if queue.serial != serial {
                return Ok(Read::Superseded);
            }
            if queue.seek.is_none() && queue.cursor < queue.packets.len() {
                queue.take(shared.reach, packet)?;
                drop(queue);
                shared.changed.notify_all();
                return Ok(Read::Packet);
            }
            if queue.seek.is_none() {
                match &queue.end {
                    Some(End::Finished) => return Ok(Read::End),
                    Some(End::Failed(message)) => return Err(Error::Worker(message.clone())),
                    None => {}
                }
            }
            queue = shared.changed.wait(queue);
        }
    }

    pub fn seek(&self, target_us: i64) -> u64 {
        let mut queue = self.shared.lock();
        let serial = self.shared.seek(&mut queue, target_us);
        drop(queue);
        self.shared.changed.notify_all();
        serial
    }
}

impl std::fmt::Debug for Readahead {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let queue = self.shared.lock();
        formatter
            .debug_struct("Readahead")
            .field("packets", &queue.packets.len())
            .field("cursor", &queue.cursor)
            .field("serial", &queue.serial)
            .finish_non_exhaustive()
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock()
    }

    fn to_us(&self, stamp: Option<i64>) -> Option<i64> {
        stamp.map(|stamp| unsafe {
            avutil::av_rescale_q(stamp, self.time_base, avutil::AV_TIME_BASE_Q)
        })
    }

    fn seek(&self, queue: &mut Queue, target_us: i64) -> u64 {
        queue.serial += 1;
        match queue.seek.is_none().then(|| queue.held_keyframe(target_us)) {
            Some(Some(index)) => queue.rewind_to(index),
            _ => {
                queue.epoch += 1;
                queue.seek = Some(target_us);
                self.interrupt.abort();
            }
        }
        queue.serial
    }

    fn run(&self, mut demuxer: Demuxer) {
        demuxer.read_only_video();
        let mut packet = match Packet::new() {
            Ok(packet) => packet,
            Err(error) => {
                self.finish(None, End::Failed(error.to_string()));
                return;
            }
        };
        while let Some(action) = self.next_action() {
            match action {
                Action::Seek { target_us, epoch } => {
                    self.interrupt.resume();
                    let sought = demuxer.seek_us(target_us);
                    let mut queue = self.lock();
                    if queue.epoch != epoch {
                        continue;
                    }
                    queue.seek = None;
                    queue.clear();
                    if let Err(error) = sought {
                        queue.end = Some(End::Failed(error.to_string()));
                    }
                    drop(queue);
                    self.changed.notify_all();
                }
                Action::Read { epoch } => {
                    let read = demuxer.read(&mut packet);
                    let ending = match read {
                        Ok(true) => None,
                        Ok(false) => Some(End::Finished),
                        Err(error) => Some(End::Failed(error.to_string())),
                    };
                    match ending {
                        Some(end) => self.finish(Some(epoch), end),
                        None => {
                            let held = match Packet::new() {
                                Ok(fresh) => std::mem::replace(&mut packet, fresh),
                                Err(error) => {
                                    self.finish(Some(epoch), End::Failed(error.to_string()));
                                    continue;
                                }
                            };
                            self.hold(epoch, held);
                        }
                    }
                }
            }
        }
    }

    fn next_action(&self) -> Option<Action> {
        let mut queue = self.lock();
        loop {
            if queue.closed {
                return None;
            }
            if let Some(target_us) = queue.seek {
                return Some(Action::Seek {
                    target_us,
                    epoch: queue.epoch,
                });
            }
            if queue.end.is_none() && !queue.is_full(self.reach) {
                return Some(Action::Read { epoch: queue.epoch });
            }
            queue = self.changed.wait(queue);
        }
    }

    fn hold(&self, epoch: u64, packet: Packet) {
        let mut queue = self.lock();
        if queue.epoch != epoch || queue.seek.is_some() {
            return;
        }
        let held = Held {
            at_us: self.to_us(packet.dts().or_else(|| packet.pts())),
            pts_us: self.to_us(packet.pts().or_else(|| packet.dts())),
            key: packet.is_key(),
            bytes: packet.size() + PACKET_OVERHEAD,
            packet,
        };
        queue.ahead_bytes += held.bytes;
        queue.packets.push_back(held);
        drop(queue);
        self.changed.notify_all();
    }

    fn finish(&self, epoch: Option<u64>, end: End) {
        let mut queue = self.lock();
        if epoch.is_some_and(|epoch| queue.epoch != epoch || queue.seek.is_some()) {
            return;
        }
        queue.end = Some(end);
        drop(queue);
        self.changed.notify_all();
    }
}

impl Queue {
    fn clear(&mut self) {
        self.packets.clear();
        self.cursor = 0;
        self.ahead_bytes = 0;
        self.behind_bytes = 0;
        self.end = None;
    }

    fn is_full(&self, reach: Reach) -> bool {
        self.ahead_bytes >= reach.ahead_bytes || self.ahead() >= reach.ahead
    }

    fn ahead(&self) -> Duration {
        let first = self.packets.get(self.cursor).and_then(|held| held.at_us);
        let last = self.packets.back().and_then(|held| held.at_us);
        span(first, last)
    }

    fn behind(&self) -> Duration {
        let first = self.packets.front().and_then(|held| held.at_us);
        let current = self.packets.get(self.cursor).and_then(|held| held.at_us);
        span(first, current)
    }

    fn take(&mut self, reach: Reach, packet: &mut Packet) -> Result<()> {
        let held = &self.packets[self.cursor];
        held.packet.share_into(packet)?;
        self.ahead_bytes -= held.bytes;
        self.behind_bytes += held.bytes;
        self.cursor += 1;
        while self.cursor > 0
            && (self.behind_bytes > reach.behind_bytes || self.behind() > reach.behind)
        {
            let Some(dropped) = self.packets.pop_front() else {
                break;
            };
            self.behind_bytes -= dropped.bytes;
            self.cursor -= 1;
        }
        Ok(())
    }

    fn held_keyframe(&self, target_us: i64) -> Option<usize> {
        let covered = matches!(self.end, Some(End::Finished))
            || self
                .packets
                .iter()
                .any(|held| held.pts_us.is_some_and(|pts| pts >= target_us));
        if !covered {
            return None;
        }
        self.packets
            .iter()
            .rposition(|held| held.key && held.pts_us.is_some_and(|pts| pts <= target_us))
    }

    fn rewind_to(&mut self, index: usize) {
        let total = self.ahead_bytes + self.behind_bytes;
        let behind: usize = self.packets.iter().take(index).map(|held| held.bytes).sum();
        self.cursor = index;
        self.behind_bytes = behind;
        self.ahead_bytes = total - behind;
    }
}

fn span(first: Option<i64>, last: Option<i64>) -> Duration {
    match (first, last) {
        (Some(first), Some(last)) if last > first => {
            Duration::from_micros(u64::try_from(last - first).unwrap_or(0))
        }
        _ => Duration::ZERO,
    }
}
