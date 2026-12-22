use std::collections::VecDeque;
use std::time::{Duration, Instant};

use rikka_remote_wire::{Input, InputAck, InputEvent, PlacedEvent, Pointing, Position, Travel};

const MOTION_SPACING: Duration = Duration::from_millis(2);
const FIRST_REPEAT: Duration = Duration::from_millis(10);
const LONGEST_REPEAT: Duration = Duration::from_millis(80);
const MOST_EVENTS: usize = 40;

/// The viewer's half of the input channel.
///
/// Motion is sent as a running total and events are repeated until they are acknowledged, so
/// a lost datagram never holds back the ones behind it.
#[derive(Debug, Default)]
pub struct InputSender {
    seq: u32,
    pointer: Option<Pointing>,
    travelled: (f64, f64),
    events: VecDeque<PlacedEvent>,
    first: u32,
    sent_events: u32,
    moved: bool,
    acknowledged: Option<u32>,
    sent_at: Option<Instant>,
    repeat: Duration,
}

impl InputSender {
    #[must_use]
    pub fn new() -> InputSender {
        InputSender::default()
    }

    pub fn move_to(&mut self, at: Position) {
        self.point(Pointing::At(at));
    }

    pub fn move_by(&mut self, dx: f64, dy: f64) {
        self.travelled.0 += dx;
        self.travelled.1 += dy;
        self.point(Pointing::Travelled(Travel {
            x: units(self.travelled.0),
            y: units(self.travelled.1),
        }));
    }

    pub fn push(&mut self, event: InputEvent) {
        self.events.push_back(PlacedEvent {
            pointer: self.pointer,
            event,
        });
    }

    pub fn acknowledge(&mut self, ack: InputAck) {
        if self.acknowledged.is_none_or(|known| ack.input > known) {
            self.acknowledged = Some(ack.input);
        }
        let applied = ack.next_event.min(self.sent_events);
        while self.first < applied && self.events.pop_front().is_some() {
            self.first += 1;
        }
    }

    /// When [`InputSender::poll`] next has something to send.
    #[must_use]
    pub fn wake_at(&self) -> Option<Instant> {
        let sent = self.sent_at?;
        if self.has_unsent_events() {
            return Some(sent);
        }
        if self.has_unsent_motion() {
            return Some(sent + MOTION_SPACING);
        }
        let settled =
            self.events.is_empty() && self.acknowledged.is_some_and(|known| known + 1 >= self.seq);
        (!settled).then_some(sent + self.repeat)
    }

    /// The datagram to send at `now`, if one is due.
    pub fn poll(&mut self, now: Instant) -> Option<Input> {
        let fresh = self.has_unsent_motion() || self.has_unsent_events();
        let due = match self.sent_at {
            None => fresh,
            Some(_) => self.wake_at().is_some_and(|at| at <= now),
        };
        if !due {
            return None;
        }
        self.repeat = match fresh {
            true => FIRST_REPEAT,
            false => (self.repeat * 2).min(LONGEST_REPEAT),
        };
        let whole = self.fits_whole();
        let events: Vec<PlacedEvent> = self.events.iter().take(MOST_EVENTS).copied().collect();
        let input = Input {
            seq: self.seq,
            pointer: match whole {
                true => self.pointer,
                false => events.last().and_then(|placed| placed.pointer),
            },
            first: self.first,
            events,
        };
        self.seq += 1;
        self.sent_events = self.sent_events.max(self.first + input.events.len() as u32);
        self.moved &= !whole;
        self.sent_at = Some(now);
        Some(input)
    }

    fn point(&mut self, pointer: Pointing) {
        self.moved |= self.pointer != Some(pointer);
        self.pointer = Some(pointer);
    }

    fn fits_whole(&self) -> bool {
        self.events.len() <= MOST_EVENTS
    }

    fn has_unsent_motion(&self) -> bool {
        self.moved && self.fits_whole()
    }

    fn has_unsent_events(&self) -> bool {
        let room = self.first + MOST_EVENTS as u32;
        let queued = self.first + self.events.len() as u32;
        self.sent_events < queued.min(room)
    }
}

/// One thing the desktop does with the input it received.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InputAction {
    MoveTo(Position),
    MoveBy { dx: f64, dy: f64 },
    Event(InputEvent),
}

/// The desktop's half of the input channel: applies everything once and in order.
#[derive(Debug, Default)]
pub struct InputReceiver {
    newest: Option<u32>,
    next_event: u32,
    at: Option<Position>,
    travel: Travel,
}

impl InputReceiver {
    #[must_use]
    pub fn new() -> InputReceiver {
        InputReceiver::default()
    }

    /// Appends what `input` adds to the ones before it and returns what to acknowledge.
    pub fn receive(&mut self, input: &Input, actions: &mut Vec<InputAction>) -> InputAck {
        if input.first <= self.next_event {
            let known = (self.next_event - input.first) as usize;
            for placed in input.events.iter().skip(known) {
                if let InputEvent::Button { .. } = placed.event {
                    self.at = None;
                }
                self.point(placed.pointer, actions);
                actions.push(InputAction::Event(placed.event));
                self.next_event += 1;
            }
            if self.newest.is_none_or(|newest| input.seq > newest) {
                self.newest = Some(input.seq);
                self.point(input.pointer, actions);
            }
        }
        InputAck {
            input: self.newest.unwrap_or_default(),
            next_event: self.next_event,
        }
    }

    fn point(&mut self, pointer: Option<Pointing>, actions: &mut Vec<InputAction>) {
        match pointer {
            Some(Pointing::At(at)) if self.at != Some(at) => {
                self.at = Some(at);
                actions.push(InputAction::MoveTo(at));
            }
            Some(Pointing::Travelled(travel)) if travel != self.travel => {
                let (dx, dy) = travel.since(self.travel);
                self.travel = travel;
                self.at = None;
                actions.push(InputAction::MoveBy { dx, dy });
            }
            _ => {}
        }
    }
}

fn units(pixels: f64) -> i32 {
    (pixels * Travel::UNITS_PER_PIXEL).round() as i64 as i32
}
