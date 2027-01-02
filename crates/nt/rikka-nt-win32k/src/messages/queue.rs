use std::collections::VecDeque;

use rikka_nt_abi::NtStatus;
use rikka_nt_kernel::subsystem::{
    Deadline, Event, ObjectRef, current_thread_id, monotonic_nanoseconds, new_event,
    wait_with_event, wait_with_event_alertably,
};
use rikka_nt_shared::{Mutex, OnceLock};

use super::completions::Completions;
use super::offer::{Offer, Verdict};
use super::send::{Answered, Sent};
use super::{
    Filter, Message, WM_DISPATCH_NOTIFY, WM_MOUSEMOVE, WM_PAINT, WM_QUIT, WM_TIMER, call_window,
    kinds, milliseconds,
};
use crate::caret::BLINK_ROUTINE;
use crate::contacts::Told;
use crate::keyboard::KeyStates;
use crate::layout::client_info;
use crate::mouse::{self, HOVER_ROUTINE, MouseInput};
use crate::paint;
use crate::raw::Report;
use crate::record::Record;
use crate::session::Session;
use crate::tasks::Task;
use crate::threads::{ThreadState, client_field};

const NANOSECONDS_PER_MILLISECOND: u64 = 1_000_000;

#[derive(Clone, Debug)]
pub(crate) enum Input {
    Mouse(MouseInput),
    PointerLeft,
    Contact(Box<Told>),
    Raw {
        window: u32,
        report: Report,
    },
    Key {
        window: u32,
        number: u32,
        key: u8,
        bits: u32,
        unit: u16,
        keys: Box<KeyStates>,
    },
    Turn {
        window: u32,
    },
}

impl Input {
    fn kind(&self) -> u32 {
        match self {
            Self::Mouse(mouse) if mouse.number != WM_MOUSEMOVE => kinds::BUTTON,
            Self::Mouse(_) | Self::PointerLeft => kinds::MOTION,
            Self::Contact(told) if !told.is_update() => kinds::BUTTON,
            Self::Contact(_) => kinds::MOTION,
            Self::Raw { .. } => kinds::RAW,
            Self::Key { .. } | Self::Turn { .. } => kinds::KEY,
        }
    }

    fn is_motion(&self) -> bool {
        matches!(self, Self::Mouse(mouse) if mouse.number == WM_MOUSEMOVE)
    }

    fn message(&self, session: &Session, thread: &ThreadState, offer: &Offer) -> Option<Message> {
        let plain = |message: Message| (offer.weigh(&message) != Verdict::Left).then_some(message);
        match self {
            Self::Mouse(mouse) => mouse::message(session, thread, mouse, offer),
            Self::PointerLeft => {
                if offer.take() {
                    mouse::leave_others(session, thread, 0, 0);
                }
                None
            }
            Self::Contact(told) => told.message(session, thread, offer),
            Self::Raw { window, report } => {
                const WM_INPUT: u32 = 0x00ff;
                let message = Message::new(*window, WM_INPUT, 0, 0);
                match offer.weigh(&message) {
                    Verdict::Left => None,
                    Verdict::Seen => Some(message),
                    Verdict::Taken => Some(Message {
                        long: thread.reports.lock().keep(report.clone()),
                        ..message
                    }),
                }
            }
            Self::Key {
                window,
                number,
                key,
                bits,
                unit,
                ..
            } => plain(Message {
                private: (*unit).into(),
                ..Message::new(*window, *number, (*key).into(), (*bits).into())
            }),
            Self::Turn { window } => plain(Message::new(*window, WM_DISPATCH_NOTIFY, 0, 0)),
        }
    }

    fn keys(&self) -> Option<&KeyStates> {
        match self {
            Self::Mouse(MouseInput { keys, .. }) | Self::Key { keys, .. } => Some(keys),
            Self::PointerLeft | Self::Contact(_) | Self::Raw { .. } | Self::Turn { .. } => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Timer {
    window: u32,
    identifier: u64,
    period: u64,
    due: u64,
    routine: u64,
    is_system: bool,
    is_told: bool,
}

impl Timer {
    fn is_internal(&self) -> bool {
        matches!(self.routine, BLINK_ROUTINE | HOVER_ROUTINE)
    }

    fn restart(&mut self, now: u64) {
        self.due = now + self.period;
        self.is_told = false;
    }

    fn number(&self) -> u32 {
        const WM_SYSTIMER: u32 = 0x0118;
        if self.is_system {
            WM_SYSTIMER
        } else {
            WM_TIMER
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Queued {
    pub(super) serial: u64,
    pub(super) time: u32,
    input: Input,
}

#[derive(Debug, Default)]
pub(super) struct Pending {
    tasks: VecDeque<Task>,
    posted: VecDeque<Message>,
    input: VecDeque<Queued>,
    last_serial: u64,
    sent: VecDeque<Sent>,
    pub(super) answers: VecDeque<Answered>,
    quit: Option<i32>,
    timers: Vec<Timer>,
    next_timer: u64,
    news: u32,
    is_paint_told: bool,
}

struct Seen {
    waiting: u32,
    news: u32,
}

impl Pending {
    fn waiting(&self) -> u32 {
        let now = monotonic_nanoseconds();
        let input = self.input.iter().map(|queued| queued.input.kind());
        let mut waiting = input.fold(0, |all, kind| all | kind);
        if !self.posted.is_empty() || self.quit.is_some() {
            waiting |= kinds::POSTED | kinds::ANY_POSTED;
        }
        if !self.sent.is_empty() || !self.answers.is_empty() || !self.tasks.is_empty() {
            waiting |= kinds::SENT;
        }
        let mut timers = self.timers.iter().filter(|timer| !timer.is_internal());
        if timers.any(|timer| timer.due <= now) {
            waiting |= kinds::TIMER;
        }
        waiting
    }
}

#[derive(Debug)]
pub(crate) enum Tracked {
    Input(Input),
    Other,
    Quit,
}

#[derive(Debug)]
pub(crate) struct Queue {
    pub(super) pending: Mutex<Pending>,
    pub(crate) wake: Event,
    completions: OnceLock<Completions>,
    pub(crate) record: Record,
}

impl Queue {
    pub(crate) fn new(record: Record) -> Result<Self, NtStatus> {
        Ok(Self {
            pending: Mutex::default(),
            wake: new_event(false),
            completions: OnceLock::new(),
            record,
        })
    }

    pub(crate) fn completions(&self) -> Result<&Completions, NtStatus> {
        if let Some(completions) = self.completions.get() {
            return Ok(completions);
        }
        let made = Completions::new()?;
        self.record.must_ask();
        Ok(self.completions.get_or_init(|| made))
    }

    fn add(&self, kinds: u32, change: impl FnOnce(&mut Pending)) {
        let mut pending = self.pending.lock();
        change(&mut pending);
        pending.news |= kinds;
        drop(pending);
        self.record.note(kinds);
        self.wake();
    }

    pub(super) fn wake_for_news(&self) {
        if self.pending.lock().news != 0 {
            self.wake();
        }
    }

    pub(crate) fn wake(&self) {
        if let Err(status) = self.wake.set() {
            tracing::error!(%status, "failed to wake message queue");
        }
    }

    pub(crate) fn post(&self, message: Message) {
        self.add(kinds::POSTED | kinds::ANY_POSTED, |pending| {
            pending.posted.push_back(message);
        });
    }

    pub(crate) fn post_input(&self, mut input: Input) {
        self.add(input.kind(), |pending| {
            let is_outdated = match (&mut input, pending.input.back().map(|last| &last.input)) {
                (Input::Contact(told), Some(Input::Contact(before))) => told.succeed(before),
                (input, Some(before)) => input.is_motion() && before.is_motion(),
                (_, None) => false,
            };
            if is_outdated {
                pending.input.pop_back();
            }
            pending.last_serial += 1;
            pending.input.push_back(Queued {
                serial: pending.last_serial,
                time: milliseconds(),
                input,
            });
        });
    }

    pub(crate) fn skip_frame(&self, frame: u32) {
        let mut pending = self.pending.lock();
        pending
            .input
            .retain(|queued| !matches!(&queued.input, Input::Contact(told) if told.is_of(frame)));
    }

    pub(crate) fn want_paint(&self) {
        self.add(kinds::PAINT, |_| {});
    }

    pub(crate) fn take_reports(&self, mut fits: impl FnMut(&Report) -> bool) -> Vec<Report> {
        let mut pending = self.pending.lock();
        let mut taken = Vec::new();
        let mut is_full = false;
        pending.input.retain(|queued| match &queued.input {
            Input::Raw { report, .. } if !is_full && fits(report) => {
                taken.push(report.clone());
                false
            }
            Input::Raw { .. } => {
                is_full = true;
                true
            }
            _ => true,
        });
        taken
    }

    pub(crate) fn post_task(&self, task: Task) {
        self.add(kinds::SENT, |pending| pending.tasks.push_back(task));
    }

    pub(crate) fn post_quit(&self, code: i32) {
        self.add(kinds::POSTED | kinds::ANY_POSTED, |pending| {
            pending.quit = Some(code);
        });
    }

    pub(crate) fn set_timer(
        &self,
        window: u32,
        identifier: u64,
        milliseconds: u32,
        routine: u64,
        is_system: bool,
    ) -> u64 {
        let period = u64::from(milliseconds.max(10)) * NANOSECONDS_PER_MILLISECOND;
        let mut pending = self.pending.lock();
        let identifier = if window == 0 {
            pending.next_timer += 1;
            0x7000 + pending.next_timer
        } else {
            identifier
        };
        pending.timers.retain(|timer| {
            (timer.window, timer.identifier, timer.is_system) != (window, identifier, is_system)
        });
        pending.timers.push(Timer {
            window,
            identifier,
            period,
            due: monotonic_nanoseconds() + period,
            routine,
            is_system,
            is_told: false,
        });
        drop(pending);
        self.record.must_ask();
        self.wake();
        identifier.max(1)
    }

    pub(crate) fn kill_timer(&self, window: u32, identifier: u64, is_system: bool) -> bool {
        let mut pending = self.pending.lock();
        let before = pending.timers.len();
        pending.timers.retain(|timer| {
            (timer.window, timer.identifier, timer.is_system) != (window, identifier, is_system)
        });
        pending.timers.len() < before
    }

    pub(crate) fn forget_window(&self, window: u32) {
        let mut pending = self.pending.lock();
        pending.timers.retain(|timer| timer.window != window);
        pending
            .posted
            .retain(|message| message.window as u32 != window);
        let is_turn = |queued: &Queued| matches!(queued.input, Input::Turn { window: turned } if turned == window);
        pending.input.retain(|queued| !is_turn(queued));
        drop(pending);
        if let Some(completions) = self.completions.get() {
            completions.forget(window);
        }
    }

    pub(super) fn accept(&self, sent: Sent) {
        self.add(kinds::SENT, |pending| pending.sent.push_back(sent));
    }

    pub(super) fn accept_answer(&self, answered: Answered) {
        self.add(kinds::SENT, |pending| pending.answers.push_back(answered));
    }

    fn take_sent(&self) -> Option<Sent> {
        self.pending.lock().sent.pop_front()
    }

    fn take_answer(&self) -> Option<Answered> {
        self.pending.lock().answers.pop_front()
    }

    fn perform_tasks(&self, session: &Session) {
        loop {
            let Some(task) = self.pending.lock().tasks.pop_front() else {
                break;
            };
            task.perform(session);
        }
    }

    pub(crate) fn dispatch_sent(&self, session: &Session) {
        self.perform_tasks(session);
        while let Some(sent) = self.take_sent() {
            sent.perform(session);
        }
        while let Some(answered) = self.take_answer() {
            answered.tell();
        }
    }

    fn keep_time(&self, session: &Session) {
        let now = monotonic_nanoseconds();
        let due: Vec<(u64, u32)> = {
            let mut pending = self.pending.lock();
            let timers = pending.timers.iter_mut();
            timers
                .filter(|timer| timer.is_internal() && timer.due <= now)
                .map(|timer| {
                    timer.restart(now);
                    (timer.routine, timer.window)
                })
                .collect()
        };
        for (routine, window) in due {
            if routine == BLINK_ROUTINE {
                crate::caret::blink(session);
            } else {
                mouse::rests(session, window);
            }
        }
    }

    fn due_timer(&self, filter: &Filter, removes: bool) -> Option<Message> {
        let now = monotonic_nanoseconds();
        let mut pending = self.pending.lock();
        let timer = pending
            .timers
            .iter_mut()
            .filter(|timer| timer.due <= now && !timer.is_internal())
            .filter(|timer| filter.accepts_number(timer.number()))
            .min_by_key(|timer| timer.due)?;
        if removes {
            timer.restart(now);
        }
        let (window, identifier, routine) = (timer.window, timer.identifier, timer.routine);
        let number = timer.number();
        drop(pending);
        filter
            .accepts_window(window)
            .then(|| Message::new(window, number, identifier, routine))
    }

    fn next_due(&self) -> Deadline {
        let pending = self.pending.lock();
        pending
            .timers
            .iter()
            .filter(|timer| !timer.is_told)
            .map(|timer| timer.due)
            .min()
            .map_or(Deadline::Never, Deadline::Monotonic)
    }

    fn take_posted(&self, filter: &Filter, removes: bool) -> Option<Message> {
        let posted: Vec<Message> = self.pending.lock().posted.iter().copied().collect();
        let index = posted.iter().position(|message| filter.accepts(message))?;
        if removes {
            return self.pending.lock().posted.remove(index);
        }
        Some(posted[index])
    }

    fn take_input(&self, session: &Session, filter: &Filter, removes: bool) -> Option<Message> {
        let thread = session.threads.get(current_thread_id())?;
        let wanted = kinds::of(filter);
        let mut seen = 0;
        loop {
            let queued = self.next_queued(seen, wanted)?;
            seen = queued.serial;
            let input = &queued.input;
            let offer = Offer::new(self, filter, removes, &queued);
            let message = input.message(session, &thread, &offer);
            if offer.is_taken()
                && let Some(keys) = input.keys()
            {
                *thread.keys.lock() = *keys;
            }
            if let Some(message) = message {
                return Some(Message {
                    time: queued.time,
                    ..message
                });
            }
        }
    }

    fn next_queued(&self, after: u64, wanted: u32) -> Option<Queued> {
        let pending = self.pending.lock();
        let mut queued = pending.input.iter();
        queued
            .find(|queued| queued.serial > after && queued.input.kind() & wanted != 0)
            .cloned()
    }

    pub(super) fn take_queued(&self, serial: u64) -> bool {
        let mut pending = self.pending.lock();
        let mut queued = pending.input.iter();
        let Some(index) = queued.position(|queued| queued.serial == serial) else {
            return false;
        };
        pending.input.remove(index).is_some()
    }

    pub(crate) fn poll(
        &self,
        session: &Session,
        filter: &Filter,
        removes: bool,
    ) -> Option<Message> {
        self.pending.lock().news &= !(kinds::of(filter) | kinds::SENT);
        self.collect();
        self.dispatch_sent(session);
        self.keep_time(session);
        self.record.begin_look();
        let _ = client_field(client_info::LOOKS).write(0u64);
        let found = self.find(session, filter, removes);
        if found.is_some() || *filter != Filter::EVERYTHING {
            self.record.note_unknown();
            return found;
        }
        let pending = self.pending.lock();
        self.record.note(pending.waiting());
        if !pending.timers.is_empty() || self.completions.get().is_some() {
            self.record.must_ask();
        }
        found
    }

    fn find(&self, session: &Session, filter: &Filter, removes: bool) -> Option<Message> {
        if filter.kinds & kinds::POSTED != 0 {
            if let Some(message) = self.take_posted(filter, removes) {
                return Some(message);
            }
            let mut pending = self.pending.lock();
            if let Some(code) = pending.quit {
                if removes {
                    pending.quit = None;
                }
                return Some(Message::new(0, WM_QUIT, i64::from(code) as u64, 0));
            }
        }
        const INPUT: u32 = kinds::KEY | kinds::MOTION | kinds::BUTTON | kinds::RAW;
        if filter.kinds & INPUT != 0
            && let Some(message) = self.take_input(session, filter, removes)
        {
            return Some(message);
        }
        if filter.kinds & kinds::PAINT != 0 && filter.accepts_number(WM_PAINT) {
            let thread = current_thread_id();
            paint::paint_frames(session, thread);
            let accepts = |window| filter.accepts_window(window);
            if let Some(window) = paint::next_to_paint(session, thread, accepts) {
                if removes {
                    paint::take_paint_message(session, window);
                }
                return Some(Message::new(window, WM_PAINT, 0, 0));
            }
        }
        if filter.kinds & kinds::TIMER == 0 {
            return None;
        }
        self.due_timer(filter, removes)
    }

    pub(crate) fn wait(&self, session: &Session, filter: &Filter) -> Result<Message, NtStatus> {
        loop {
            if let Some(message) = self.poll(session, filter, true) {
                return Ok(message);
            }
            if let Some(thread) = session.threads.get(current_thread_id()) {
                thread.note_idle(session);
            }
            self.rest(session)?;
        }
    }

    pub(crate) fn wait_while_tracking(&self, session: &Session) -> Result<Tracked, NtStatus> {
        loop {
            self.dispatch_sent(session);
            let queued = self.pending.lock().input.pop_front();
            match queued.map(|queued| queued.input) {
                Some(Input::Turn { window }) => {
                    call_window(session, window, WM_DISPATCH_NOTIFY, 0, 0);
                    return Ok(Tracked::Other);
                }
                Some(input) => return Ok(Tracked::Input(input)),
                None => {}
            }
            match self.poll(session, &Filter::EVERYTHING, true) {
                Some(message) if message.number == WM_QUIT => {
                    self.post_quit(message.wide as i32);
                    return Ok(Tracked::Quit);
                }
                Some(message) if message.window != 0 => {
                    let window = message.window as u32;
                    call_window(session, window, message.number, message.wide, message.long);
                    return Ok(Tracked::Other);
                }
                Some(_) => return Ok(Tracked::Other),
                None => {
                    self.rest(session)?;
                    if self.pending.lock().tasks.is_empty() {
                        continue;
                    }
                    self.dispatch_sent(session);
                    return Ok(Tracked::Other);
                }
            }
        }
    }

    pub(crate) fn rest(&self, session: &Session) -> Result<(), NtStatus> {
        let has_news = self.look(session).news != 0;
        if has_news {
            return Ok(());
        }
        self.rest_with(session, &[], Deadline::Never, false)
            .map(drop)
    }

    pub(crate) fn rest_with(
        &self,
        session: &Session,
        objects: &[ObjectRef],
        end: Deadline,
        is_alertable: bool,
    ) -> Result<Option<usize>, NtStatus> {
        session.display.flush();
        let wait = if is_alertable {
            wait_with_event_alertably
        } else {
            wait_with_event
        };
        let deadline = match (end, self.next_due()) {
            (Deadline::Monotonic(end), Deadline::Monotonic(due)) => {
                Deadline::Monotonic(end.min(due))
            }
            (Deadline::Never, due) => due,
            (end, _) => end,
        };
        let woken = match self.completions.get() {
            Some(completions) => {
                let mut all = objects.to_vec();
                all.push(completions.port().clone());
                wait(&all, &self.wake, deadline)?
            }
            None => wait(objects, &self.wake, deadline)?,
        };
        Ok(woken.filter(|index| *index < objects.len()))
    }

    fn collect(&self) {
        if let Some(completions) = self.completions.get() {
            completions.collect(self, None);
        }
    }

    fn look(&self, session: &Session) -> Seen {
        self.collect();
        self.keep_time(session);
        let has_paint = paint::has_unpainted(session, current_thread_id());
        let now = monotonic_nanoseconds();
        let mut pending = self.pending.lock();
        let mut waiting = pending.waiting();
        if has_paint {
            waiting |= kinds::PAINT;
        }
        let mut news = 0;
        if has_paint && !pending.is_paint_told {
            news |= kinds::PAINT;
        }
        pending.is_paint_told = has_paint;
        for timer in &mut pending.timers {
            if timer.due <= now && !timer.is_told && !timer.is_internal() {
                timer.is_told = true;
                news |= kinds::TIMER;
            }
        }
        pending.news |= news;
        Seen { waiting, news }
    }

    pub(crate) fn has(&self, session: &Session, kinds: u32, takes_old: bool) -> bool {
        let waiting = self.look(session).waiting;
        let news = self.pending.lock().news;
        let wanted = if takes_old { waiting } else { news & waiting };
        wanted & kinds != 0
    }

    pub(crate) fn state(&self, session: &Session, kinds: u32, takes: bool) -> (u32, u32) {
        let waiting = self.look(session).waiting & kinds;
        let mut pending = self.pending.lock();
        let news = pending.news & kinds;
        if takes {
            pending.news &= !kinds;
        }
        (waiting, news)
    }
}
