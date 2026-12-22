use std::time::{Duration, Instant};

use rikka_remote_link::{InputAction, InputReceiver, InputSender};
use rikka_remote_wire::{Button, Input, InputEvent, Position};

const STEP: Duration = Duration::from_millis(1);

fn key(code: u16, pressed: bool) -> InputEvent {
    InputEvent::Key { code, pressed }
}

struct Channel {
    sender: InputSender,
    receiver: InputReceiver,
    now: Instant,
    actions: Vec<InputAction>,
    sent: usize,
}

impl Channel {
    fn new() -> Channel {
        Channel {
            sender: InputSender::new(),
            receiver: InputReceiver::new(),
            now: Instant::now(),
            actions: Vec::new(),
            sent: 0,
        }
    }

    fn step(&mut self, mut arrives: impl FnMut(usize) -> bool) {
        while let Some(input) = self.sender.poll(self.now) {
            let index = self.sent;
            self.sent += 1;
            if arrives(index) {
                self.deliver(&input);
            }
        }
        self.now += STEP;
    }

    fn deliver(&mut self, input: &Input) {
        let ack = self.receiver.receive(input, &mut self.actions);
        self.sender.acknowledge(ack);
    }

    fn events(&self) -> Vec<InputEvent> {
        self.actions
            .iter()
            .filter_map(|action| match action {
                InputAction::Event(event) => Some(*event),
                _ => None,
            })
            .collect()
    }

    fn travelled(&self) -> (f64, f64) {
        self.actions
            .iter()
            .fold((0.0, 0.0), |(x, y), action| match action {
                InputAction::MoveBy { dx, dy } => (x + dx, y + dy),
                _ => (x, y),
            })
    }
}

#[test]
fn every_event_and_the_whole_way_arrive_once_over_a_lossy_link() {
    let mut channel = Channel::new();
    let mut expected = Vec::new();
    for step in 0..400_u16 {
        channel.sender.move_by(0.3, -1.7);
        if step % 7 == 0 {
            let event = key(step, step % 2 == 0);
            channel.sender.push(event);
            expected.push(event);
        }
        channel.step(|index| index % 3 == 1);
    }
    for _ in 0..500 {
        channel.step(|index| index % 3 == 1);
    }
    assert_eq!(channel.events(), expected);
    let (x, y) = channel.travelled();
    assert!((x - 120.0).abs() < 0.01 && (y + 680.0).abs() < 0.01);
    assert_eq!(
        channel.sender.wake_at(),
        None,
        "nothing is repeated once acknowledged"
    );
}

#[test]
fn a_click_lands_where_the_pointer_was_when_it_happened() {
    let mut channel = Channel::new();
    let (target, beyond) = (Position { x: 10, y: 20 }, Position { x: 900, y: 20 });
    let click = InputEvent::Button {
        button: Button::Primary,
        pressed: true,
    };
    channel.sender.move_to(target);
    channel.sender.push(click);
    channel.sender.move_to(beyond);
    channel.step(|_| true);
    assert_eq!(
        channel.actions,
        [
            InputAction::MoveTo(target),
            InputAction::Event(click),
            InputAction::MoveTo(beyond),
        ]
    );
}

#[test]
fn a_second_click_without_motion_returns_to_its_place() {
    let mut channel = Channel::new();
    let target = Position { x: 10, y: 20 };
    let press = |pressed| InputEvent::Button {
        button: Button::Primary,
        pressed,
    };
    channel.sender.move_to(target);
    channel.step(|_| true);
    channel.actions.clear();
    channel.sender.move_to(target);
    channel.sender.push(press(true));
    channel.step(|_| true);
    assert_eq!(
        channel.actions,
        [InputAction::MoveTo(target), InputAction::Event(press(true))],
        "the desktop's pointer may have moved on its own since"
    );
    channel.actions.clear();
    channel.sender.move_by(0.0, 0.0);
    channel.sender.push(press(false));
    channel.step(|_| true);
    assert_eq!(
        channel.actions,
        [InputAction::Event(press(false))],
        "a locked pointer presses where it is"
    );
}

#[test]
fn late_and_repeated_datagrams_change_nothing() {
    let mut channel = Channel::new();
    channel.sender.move_to(Position { x: 1, y: 1 });
    channel.sender.push(key(30, true));
    let early = channel.sender.poll(channel.now).unwrap();
    channel.now += Duration::from_millis(5);
    channel.sender.move_to(Position { x: 2, y: 2 });
    let late = channel.sender.poll(channel.now).unwrap();
    channel.deliver(&late);
    let applied = channel.actions.len();
    channel.deliver(&early);
    channel.deliver(&late);
    assert_eq!(channel.actions.len(), applied);
    assert_eq!(channel.events(), [key(30, true)]);
}

#[test]
fn a_burst_larger_than_one_datagram_still_arrives_in_order() {
    let mut channel = Channel::new();
    let expected: Vec<InputEvent> = (0..300).map(|code| key(code, true)).collect();
    for event in &expected {
        channel.sender.push(*event);
    }
    for _ in 0..200 {
        channel.step(|index| index % 4 != 2);
    }
    assert_eq!(channel.events(), expected);
}

#[test]
fn an_interrupted_path_is_not_flooded_however_much_waits() {
    let mut channel = Channel::new();
    for code in 0..100 {
        channel.sender.move_by(1.0, 0.0);
        channel.sender.push(key(code, true));
    }
    for _ in 0..1000 {
        channel.step(|_| false);
    }
    assert!(channel.sent <= 20, "{} datagrams in a second", channel.sent);
    for _ in 0..500 {
        channel.step(|_| true);
    }
    assert_eq!(channel.events().len(), 100);
    assert_eq!(channel.travelled(), (100.0, 0.0));
}

#[test]
fn motion_is_gathered_while_events_leave_at_once() {
    let mut channel = Channel::new();
    channel.sender.move_by(1.0, 0.0);
    assert!(channel.sender.poll(channel.now).is_some());
    channel.sender.move_by(1.0, 0.0);
    assert!(channel.sender.poll(channel.now).is_none());
    channel.sender.push(key(57, true));
    assert!(channel.sender.poll(channel.now).is_some());
}
