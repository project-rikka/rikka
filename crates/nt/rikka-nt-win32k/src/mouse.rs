use crate::activation;
use crate::contacts::{self, MouseSaid};
use crate::geometry::Point;
use crate::input::{WM_LBUTTONDOWN, WM_MOUSEHWHEEL, WM_MOUSEWHEEL, held_buttons};
use crate::keyboard::KeyStates;
use crate::messages::{
    Input, Message, Offer, Verdict, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCHITTEST, WM_PARENTNOTIFY,
    WM_SETCURSOR, call_window, post, send,
};
use crate::session::Session;
use crate::threads::{self, ThreadState};
use crate::windows::STYLE_CHILD;

const HIT_NOWHERE: i32 = 0;
pub(crate) const HIT_CLIENT: i32 = 1;
const HIT_TRANSPARENT: i32 = -1;

const WM_NCMOUSEMOVE: u32 = 0x00a0;
const WM_NCMOUSEHOVER: u32 = 0x02a0;
const WM_MOUSEHOVER: u32 = 0x02a1;
const WM_NCMOUSELEAVE: u32 = 0x02a2;
const WM_MOUSELEAVE: u32 = 0x02a3;
const WM_XBUTTONDOWN: u32 = 0x020b;

const ACTIVATE_AND_EAT: u64 = 2;
const NO_ACTIVATE: u64 = 3;
const NO_ACTIVATE_AND_EAT: u64 = 4;

const DOUBLE_CLICK_TIME: u32 = 500;
const DOUBLE_CLICK_REACH: i32 = 2;
const WANTS_DOUBLE_CLICKS: u32 = 0x0008;
const TO_DOUBLE_CLICK: u32 = 2;
const NO_PARENT_NOTIFY: u32 = 0x0000_0004;

pub(crate) const TRACK_HOVER: u32 = 1;
pub(crate) const TRACK_LEAVE: u32 = 2;
pub(crate) const TRACK_FRAME: u32 = 0x10;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Click {
    window: u32,
    number: u32,
    time: u32,
    point: Point,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Tracking {
    pub(crate) window: u32,
    pub(crate) flags: u32,
    pub(crate) rest: Point,
    pub(crate) hover_time: u32,
}

impl Tracking {
    fn is_of_frame(&self) -> bool {
        self.flags & TRACK_FRAME != 0
    }

    fn is_at(&self, window: u32, hit: i32) -> bool {
        self.window == window && self.is_of_frame() == (hit != HIT_CLIENT)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct MouseInput {
    pub(crate) surface: u32,
    pub(crate) number: u32,
    pub(crate) wide: u64,
    pub(crate) point: Point,
    pub(crate) keys: Box<KeyStates>,
}

pub(crate) fn packed(point: Point) -> u64 {
    u64::from(point.x as u16) | u64::from(point.y as u16) << 16
}

fn is_press(number: u32) -> bool {
    matches!(number, WM_LBUTTONDOWN | 0x0204 | 0x0207 | WM_XBUTTONDOWN)
}

fn taker(session: &Session, window: u32, point: Point) -> Option<u32> {
    let corner = session.windows.lock().get(window)?.client.origin();
    let inside = [point.x - corner.x, point.y - corner.y].map(|side| side as f32 + 0.5);
    let taker = rikka_nt_graphics::taker_of_input(window.into(), inside)? as u32;
    session.windows.lock().get(taker).map(|_| taker)
}

fn hit_test(session: &Session, surface: u32, point: Point) -> Option<(u32, i32)> {
    let mut skipped = Vec::new();
    loop {
        let window = session.windows.lock().window_at(surface, point, &skipped)?;
        if let Some(taker) = taker(session, window, point) {
            return Some((taker, HIT_CLIENT));
        }
        let answer = send(session, window, WM_NCHITTEST, 0, packed(point)) as i32;
        if answer != HIT_TRANSPARENT {
            return Some((window, answer));
        }
        skipped.push(window);
    }
}

fn notify_parents(session: &Session, window: u32, number: u32, point: Point) {
    let mut at = window;
    loop {
        let parent = {
            let windows = session.windows.lock();
            let Some(child) = windows.get(at) else {
                return;
            };
            if child.style & STYLE_CHILD == 0 || child.extended_style & NO_PARENT_NOTIFY != 0 {
                return;
            }
            let Some(parent) = windows.get(child.parent) else {
                return;
            };
            (parent.handle, parent.client.origin())
        };
        let inside = Point {
            x: point.x - parent.1.x,
            y: point.y - parent.1.y,
        };
        send(
            session,
            parent.0,
            WM_PARENTNOTIFY,
            number.into(),
            packed(inside),
        );
        at = parent.0;
    }
}

fn activate(session: &Session, window: u32, hit: i32, number: u32) -> bool {
    let (top, active) = {
        let windows = session.windows.lock();
        (windows.top_level(window), windows.attention().active)
    };
    if active == window {
        return true;
    }
    let long = u64::from(hit as u16) | u64::from(number) << 16;
    let answer = call_window(session, window, WM_MOUSEACTIVATE, top.into(), long);
    if active != top && !matches!(answer, NO_ACTIVATE | NO_ACTIVATE_AND_EAT) {
        activation::activate(session, top, true);
    }
    !matches!(answer, ACTIVATE_AND_EAT | NO_ACTIVATE_AND_EAT)
}

fn is_double(thread: &ThreadState, click: Click) -> bool {
    thread.last_click.lock().is_some_and(|last| {
        last.window == click.window
            && last.number == click.number
            && click.time.wrapping_sub(last.time) <= DOUBLE_CLICK_TIME
            && (last.point.x - click.point.x).abs() <= DOUBLE_CLICK_REACH
            && (last.point.y - click.point.y).abs() <= DOUBLE_CLICK_REACH
    })
}

pub(crate) fn leave_others(session: &Session, thread: &ThreadState, window: u32, hit: i32) {
    let left: Vec<Tracking> = {
        let mut tracked = thread.tracked.lock();
        let left = tracked
            .iter()
            .filter(|tracking| !tracking.is_at(window, hit))
            .copied()
            .collect();
        tracked.retain(|tracking| tracking.is_at(window, hit));
        left
    };
    for tracking in left {
        if tracking.flags & TRACK_LEAVE != 0 {
            let number = if tracking.is_of_frame() {
                WM_NCMOUSELEAVE
            } else {
                WM_MOUSELEAVE
            };
            post(session, tracking.window, number, 0, 0);
        }
    }
}

pub(crate) const HOVER_ROUTINE: u64 = u64::MAX - 1;
const HOVER_TIMER: u64 = 0xffff_0002;
const HOVER_REACH: i32 = 2;

pub(crate) fn wait_for_rest(thread: &ThreadState, tracking: &Tracking) {
    thread.queue.set_timer(
        tracking.window,
        HOVER_TIMER,
        tracking.hover_time,
        HOVER_ROUTINE,
        true,
    );
}

pub(crate) fn stop_waiting_for_rest(thread: &ThreadState, window: u32) {
    thread.queue.kill_timer(window, HOVER_TIMER, true);
}

fn note_motion(thread: &ThreadState, window: u32, point: Point) {
    let mut tracked = thread.tracked.lock();
    let moved = tracked.iter_mut().find(|tracking| {
        let from = tracking.rest;
        tracking.window == window
            && tracking.flags & TRACK_HOVER != 0
            && ((from.x - point.x).abs() > HOVER_REACH || (from.y - point.y).abs() > HOVER_REACH)
    });
    if let Some(tracking) = moved {
        tracking.rest = point;
        wait_for_rest(thread, tracking);
    }
}

pub(crate) fn rests(session: &Session, window: u32) {
    let Ok(thread) = threads::current(session) else {
        return;
    };
    stop_waiting_for_rest(&thread, window);
    let point = session.input.pointer();
    let is_of_frame = {
        let mut tracked = thread.tracked.lock();
        let waiting = tracked
            .iter_mut()
            .find(|tracking| tracking.window == window && tracking.flags & TRACK_HOVER != 0);
        let Some(tracking) = waiting else {
            return;
        };
        tracking.flags &= !TRACK_HOVER;
        tracking.is_of_frame()
    };
    if is_of_frame {
        let hit = send(session, window, WM_NCHITTEST, 0, packed(point));
        post(session, window, WM_NCMOUSEHOVER, hit, packed(point));
        return;
    }
    let corner = {
        let windows = session.windows.lock();
        let Some(window) = windows.get(window) else {
            return;
        };
        window.client.origin()
    };
    let inside = Point {
        x: point.x - corner.x,
        y: point.y - corner.y,
    };
    let held = held_buttons(session).into();
    post(session, window, WM_MOUSEHOVER, held, packed(inside));
}

pub(crate) fn message(
    session: &Session,
    thread: &ThreadState,
    input: &MouseInput,
    offer: &Offer,
) -> Option<Message> {
    let (surface, point) = (input.surface, input.point);
    let capture = session.windows.lock().attention().capture;
    let (window, hit) = if capture != 0 {
        (capture, HIT_CLIENT)
    } else if let Some(hit) = hit_test(session, surface, point) {
        hit
    } else {
        if offer.take() {
            leave_others(session, thread, 0, HIT_NOWHERE);
        }
        return None;
    };
    let found = {
        let windows = session.windows.lock();
        windows.get(window).and_then(|target| {
            let class = windows.classes.get(target.class)?;
            Some((target.thread, target.client, class.style))
        })
    };
    let Some((owner, client, class_style)) = found else {
        offer.take();
        return None;
    };
    if owner != thread.id {
        if offer.take()
            && let Some(owner) = session.threads.get(owner)
        {
            owner.queue.post_input(Input::Mouse(input.clone()));
        }
        return None;
    }
    let click = is_press(input.number).then(|| Click {
        window,
        number: input.number,
        time: offer.time(),
        point,
    });
    let is_double = click.is_some_and(|click| is_double(thread, click));
    let number = if is_double && (class_style & WANTS_DOUBLE_CLICKS != 0 || hit != HIT_CLIENT) {
        input.number + TO_DOUBLE_CLICK
    } else {
        input.number
    };
    let is_wheel = matches!(number, WM_MOUSEWHEEL | WM_MOUSEHWHEEL);
    let mut message = if is_wheel {
        Message::new(window, number, input.wide, packed(point))
    } else if hit == HIT_CLIENT {
        let inside = Point {
            x: point.x - client.left,
            y: point.y - client.top,
        };
        Message::new(window, number, input.wide, packed(inside))
    } else {
        let extra = input.wide & 0xffff_0000;
        Message::new(
            window,
            number - WM_MOUSEMOVE + WM_NCMOUSEMOVE,
            extra | hit as u32 as u64 & 0xffff,
            packed(point),
        )
    };
    message.point = point;
    message.time = offer.time();
    let is_pointer = hit == HIT_CLIENT && contacts::is_pointer_for(window);
    let said = is_pointer.then(|| MouseSaid::of(message)).flatten();
    let message = said.as_ref().map_or(message, MouseSaid::as_pointer);
    let verdict = offer.weigh(&message);
    if verdict == Verdict::Left {
        return None;
    }
    if verdict == Verdict::Taken {
        if let Some(click) = click {
            if capture == 0 {
                notify_parents(session, window, input.number, point);
                let is_message_only =
                    { session.windows.lock().top_level(window) } == session.message_root();
                let shown = if is_message_only { surface } else { window };
                if !activate(session, shown, hit, input.number) {
                    return None;
                }
            }
            *thread.last_click.lock() = (!is_double).then_some(click);
        }
        if capture == 0 {
            if let Some(left) = session.threads.point(thread.id) {
                left.queue.post_input(Input::PointerLeft);
            }
            let long = u64::from(hit as u16) | u64::from(number) << 16;
            session.cursors.come_to(session, window);
            send(session, window, WM_SETCURSOR, window.into(), long);
            leave_others(session, thread, window, hit);
            note_motion(thread, window, point);
        }
        if let Some(said) = said {
            said.note(session, thread);
        }
    }
    Some(message)
}
