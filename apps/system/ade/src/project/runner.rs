use rikka_sync::Mutex;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ade_browser::Browser;
use ade_chat::{AskForm, QuestionQueue};
use ade_computer::{Computer, Event};
use ade_stage::{OpenedApp, Stage};
use ade_thread::{
    Answer, Ask, Assistant, Desk, DeskEvent, Job, Notice, QueuedAsk, Replies, Reply, RunOutcome,
    Store, Subagent, Thread,
};
use rikka_agent::ToolKit;
use rikka_app::prelude::*;
use rikka_assist::{App, Connection};
use rikka_llm_accounts::{ConnectedModel, Llm};
use rikka_types::Modifiers;

use crate::project::act::given;
use crate::project::browsing::Browsing;
use crate::project::handle::ProjectHandle;
use crate::project::machine::Machine;
use crate::project::machine_input::MachineInput;
use crate::project::screens::Exhibit;
use crate::project::state::Project;

pub(crate) struct Runner {
    root: PathBuf,
    built: u64,
    desk: Desk,
    connection: Connection,
    machine: Tracked<Machine>,
    apps: Tracked<Vec<OpenedApp>>,
    browsing: Tracked<Browsing>,
    asks: Tracked<QuestionQueue>,
    running: Tracked<bool>,
    busy: Tracked<bool>,
    waiting: Tracked<Vec<QueuedAsk>>,
    jobs: Tracked<Vec<Job>>,
    asked: Vec<u64>,
    pending_input: VecDeque<MachineInput>,
    driving: bool,
    watching: Arc<Mutex<Option<u64>>>,
    shown: Tracked<Option<u64>>,
    shown_filled: Tracked<u64>,
    handle: ProjectHandle,
}

pub(crate) struct Fitted {
    pub(crate) root: PathBuf,
    pub(crate) built: u64,
    pub(crate) assistant: Assistant,
}

impl Runner {
    pub(crate) fn open(
        thread: Thread,
        fitted: Fitted,
        connection: Connection,
        store: Option<Store>,
        handle: &ProjectHandle,
    ) -> Runner {
        let id = thread.id().to_owned();
        let mut desk = Desk::new(thread);
        if let Some(store) = store {
            desk.keep_in(store);
        }
        let notify = handle.clone();
        desk.watch(move |event| {
            let id = id.clone();
            notify.say(move |project| project.desk_event(&id, event));
        });
        let mut runner = Runner {
            root: PathBuf::new(),
            built: 0,
            desk,
            connection,
            machine: Tracked::default(),
            apps: Tracked::default(),
            browsing: Tracked::default(),
            asks: Tracked::default(),
            running: Tracked::new(false),
            busy: Tracked::new(false),
            waiting: Tracked::default(),
            jobs: Tracked::default(),
            asked: Vec::new(),
            pending_input: VecDeque::new(),
            driving: false,
            watching: Arc::default(),
            shown: Tracked::new(None),
            shown_filled: Tracked::new(0),
            handle: handle.clone(),
        };
        let _unequipped = runner.equip(fitted);
        runner
    }

    pub(crate) fn equip(&mut self, fitted: Fitted) -> Option<Assistant> {
        let Fitted {
            root,
            built,
            assistant,
        } = fitted;
        self.root = root;
        self.built = built;
        let previous = self.desk.equip(assistant);
        self.pending_input.clear();
        self.mirror_desk();
        self.watch();
        previous
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn built(&self) -> u64 {
        self.built
    }

    pub(crate) fn thread(&self) -> &Thread {
        self.desk.thread()
    }

    pub(crate) fn thread_mut(&mut self) -> &mut Thread {
        self.desk.thread_mut()
    }

    pub(crate) fn keep(&self) {
        self.desk.keep();
    }

    pub(crate) fn keep_in(&mut self, store: Store) {
        self.desk.keep_in(store);
    }

    pub(crate) fn machine(&self) -> &Machine {
        &self.machine
    }

    pub(crate) fn apps(&self) -> &[OpenedApp] {
        &self.apps
    }

    pub(crate) fn browser(&self) -> Option<&Browser> {
        self.stage().map(Stage::browser)
    }

    pub(crate) fn browsing(&self) -> &Browsing {
        &self.browsing
    }

    pub(crate) fn browsed(&mut self) -> bool {
        match self.browser().map(Browser::tabs) {
            Some(tabs) if self.browsing.shows(&tabs) => {
                skip_view();
                false
            }
            Some(tabs) => self.browsing.follow(tabs),
            None => false,
        }
    }

    pub(crate) fn close_browser(&self) {
        if let Some(browser) = self.browser().cloned() {
            spawn_blocking(move || browser.close_all(), |(): ()| skip_view());
        }
    }

    pub(crate) fn staged(&mut self) -> Option<Exhibit> {
        let opened = self.stage()?.apps().opened();
        let arrived = opened
            .iter()
            .filter(|app| !self.apps.iter().any(|known| known.id == app.id))
            .map(|app| Exhibit::App(app.id))
            .next_back();
        *self.apps = opened;
        arrived
    }

    pub(crate) fn close_app(&self, id: u64) {
        let Some(apps) = self.stage().map(|stage| stage.apps().clone()) else {
            return;
        };
        spawn_blocking(move || apps.close(id), |(): ()| skip_view());
    }

    pub(crate) fn assistant(&self) -> Option<&Assistant> {
        self.desk.assistant()
    }

    pub(crate) fn close_machine(&self) {
        let Some(computer) = self.computer().cloned() else {
            return;
        };
        spawn_blocking(move || computer.close(), |_closed: bool| skip_view());
    }

    pub(crate) fn is_running(&self) -> bool {
        *self.running
    }

    pub(crate) fn arriving(&self) -> Option<&Answer> {
        self.desk.answer()
    }

    pub(crate) fn watching(&self) -> Option<u64> {
        *self.shown
    }

    pub(crate) fn watch_agent(&mut self, job: u64) {
        self.show(Some(job));
    }

    pub(crate) fn watch_main(&mut self) {
        self.show(None);
    }

    fn show(&mut self, job: Option<u64>) {
        *self.watching.lock() = job;
        self.shown.set(job);
    }

    pub(crate) fn is_shown_running(&self) -> bool {
        match self.watching() {
            Some(job) => self
                .jobs
                .iter()
                .any(|shown| shown.id() == job && shown.state().is_running()),
            None => self.is_running(),
        }
    }

    pub(crate) fn shown_filled(&self) -> u64 {
        *self.shown_filled
    }

    pub(crate) fn mirror(&mut self, hand: Option<&Subagent>) {
        self.shown_filled
            .set(hand.map_or(0, |hand| hand.thread().context_tokens()));
    }

    #[must_use]
    pub(crate) fn hand(&self) -> Option<Subagent> {
        let job = self.watching()?;
        self.desk.assistant()?.subagents()?.get(job)
    }

    pub(crate) fn asking(&self) -> Option<&AskForm> {
        self.asks.open()
    }

    pub(crate) fn heard(&mut self, event: DeskEvent) {
        self.desk.heard(event);
        self.mirror_desk();
    }

    pub(crate) fn connect(&mut self, llm: &Llm) -> rikka_llm_accounts::Result<ConnectedModel> {
        self.desk.connect(llm)
    }

    pub(crate) fn ask(&mut self, hired: ConnectedModel, ask: Ask) -> ade_thread::Result<()> {
        let replies = self
            .desk
            .ask(hired, ask)
            .inspect_err(|_| self.reconnect())?;
        self.say(replies);
        Ok(())
    }

    pub(crate) fn connection(&self) -> &Connection {
        &self.connection
    }

    fn connected_apps(&self) -> Vec<String> {
        let mut kits: Vec<String> = self
            .desk
            .thread()
            .connected()
            .iter()
            .map(|kit| kit.to_string())
            .collect();
        for kit in self
            .desk
            .queued()
            .iter()
            .flat_map(|queued| queued.ask().connected())
        {
            if !kits.iter().any(|known| known.eq_ignore_ascii_case(kit)) {
                kits.push(kit.clone());
            }
        }
        kits
    }

    pub(crate) fn connecting(&self, pointed: &[App], ask: Ask) -> Ask {
        let mut connected = self.connected_apps();
        let fresh: Vec<String> = pointed
            .iter()
            .map(|app| app.kit().to_owned())
            .filter(|kit| {
                !connected
                    .iter()
                    .any(|known| known.eq_ignore_ascii_case(kit))
            })
            .collect();
        if fresh.is_empty() {
            return ask;
        }
        connected.extend(fresh.iter().cloned());
        self.connection.set_kits(connected);
        let kits: Vec<ToolKit> = fresh
            .iter()
            .filter_map(|kit| self.connection.kit(kit))
            .collect();
        let notes = kits
            .iter()
            .filter_map(|kit| self.desk.assistant()?.connected_note(kit))
            .collect();
        let names = kits.iter().map(|kit| kit.name().to_owned()).collect();
        ask.connecting(names).with_context(notes)
    }

    pub(crate) fn reconnect(&self) {
        self.connection.set_kits(self.connected_apps());
    }

    pub(crate) fn wake(&mut self, hired: ConnectedModel) -> ade_thread::Result<bool> {
        let Some(replies) = self.desk.wake(hired)? else {
            return Ok(false);
        };
        self.say(replies);
        Ok(true)
    }

    pub(crate) fn compact(&mut self, hired: ConnectedModel, focus: &str) -> ade_thread::Result<()> {
        let replies = self.desk.compact(hired, focus)?;
        self.say(replies);
        Ok(())
    }

    fn say(&mut self, replies: Replies) {
        self.running.set(true);
        self.mirror_desk();
        let thread = self.desk.thread().id().to_owned();
        stream(replies, move |project: &mut Project, reply: Reply| {
            project.replied(&thread, reply)
        });
    }

    pub(crate) fn apply(&mut self, reply: &Reply) -> RunOutcome {
        let applied = self.desk.apply(reply);
        match applied {
            RunOutcome::Finished => {
                self.running.set(false);
                self.mirror_desk();
            }
            RunOutcome::ThreadUpdated if matches!(reply, Reply::Interjected { .. }) => {
                self.mirror_desk();
            }
            RunOutcome::ThreadUpdated | RunOutcome::AnswerUpdated => {}
        }
        applied
    }

    pub(crate) fn waiting(&self) -> &[QueuedAsk] {
        &self.waiting
    }

    pub(crate) fn interject(&mut self, ask: Ask) -> Result<u64, Box<Ask>> {
        let id = self.desk.interject(ask);
        self.mirror_desk();
        id
    }

    pub(crate) fn unqueue(&mut self, id: u64) -> Option<Ask> {
        let ask = self.desk.withdraw(id);
        self.mirror_desk();
        ask
    }

    pub(crate) fn unheard(&mut self) -> Vec<Ask> {
        let unheard = self.desk.recall();
        self.mirror_desk();
        unheard
    }

    pub(crate) fn jobs(&self) -> &[Job] {
        &self.jobs
    }

    pub(crate) fn stop_job(&self, id: u64) {
        self.desk.interrupt_job(id);
    }

    pub(crate) fn is_woken(&self) -> bool {
        self.desk.is_woken()
    }

    pub(crate) fn is_busy(&self) -> bool {
        *self.busy
    }

    pub(crate) fn runs_commands(&self) -> bool {
        self.runs(ade_thread::Kind::Command)
    }

    fn runs(&self, kind: ade_thread::Kind) -> bool {
        self.jobs
            .iter()
            .any(|job| job.kind() == kind && job.state().is_running())
    }

    pub(crate) fn is_occupied(&self) -> bool {
        self.desk.is_occupied()
    }

    pub(crate) fn post(&mut self, notice: Notice) {
        if let Some(assistant) = self.desk.assistant() {
            assistant.notices().post(notice);
        }
        self.mirror_desk();
    }

    pub(crate) fn is_idle(&self) -> bool {
        self.desk.is_idle() && !self.driving && self.stage().is_none_or(|stage| !stage.is_open())
    }

    pub(crate) fn stop(&mut self) -> Vec<Ask> {
        let unheard = self.desk.stop();
        self.mirror_desk();
        unheard
    }

    pub(crate) fn halt(&mut self) {
        let _unheard = self.desk.halt();
        self.mirror_desk();
    }

    pub(crate) fn into_desk(self) -> Desk {
        self.desk
    }

    pub(crate) fn choose(&mut self, option: usize) {
        if let Some(AskForm::Questions(asking)) = self.asks.open_mut() {
            asking.choose(option);
        }
    }

    pub(crate) fn wrote(&mut self) {
        if let Some(AskForm::Questions(asking)) = self.asks.open_mut() {
            asking.wrote();
        }
    }

    pub(crate) fn back(&mut self) {
        if let Some(AskForm::Questions(asking)) = self.asks.open_mut() {
            asking.back();
        }
    }

    pub(crate) fn ahead(&mut self) {
        if let Some((id, picked)) = self.asks.ahead() {
            self.desk.respond(id, picked);
        }
    }

    pub(crate) fn reveal(&mut self, at: usize) {
        match self.asks.open_mut() {
            Some(AskForm::Secrets(asking)) => asking.reveal(at),
            Some(AskForm::Password(asking)) => asking.reveal(),
            _ => {}
        }
    }

    pub(crate) fn typed(&mut self) {
        let _changed: &mut QuestionQueue = &mut self.asks;
    }

    pub(crate) fn remember_password(&mut self, remember: bool) {
        if let Some(AskForm::Password(asking)) = self.asks.open_mut() {
            asking.remember(remember);
        }
    }

    pub(crate) fn give(&mut self) {
        if let Some((id, given)) = self.asks.give() {
            self.desk.respond(id, given);
        }
    }

    pub(crate) fn decline(&mut self) {
        if let Some((id, declined)) = self.asks.decline() {
            self.desk.respond(id, declined);
        }
    }

    pub(crate) fn queue_input(&mut self, input: MachineInput) {
        self.pending_input.push_back(input);
        self.driving();
    }

    fn mirror_desk(&mut self) {
        self.running.set(self.desk.is_answering());
        self.waiting.set(self.desk.queued().to_vec());
        self.reconnect();
        let jobs = self.desk.jobs();
        let moved = jobs.len() != self.jobs.len()
            || std::iter::zip(jobs, self.jobs.iter()).any(|(job, shown)| {
                job.id() != shown.id()
                    || job.state() != shown.state()
                    || job.label() != shown.label()
            });
        if moved {
            *self.jobs = jobs.to_vec();
        }
        let waking = self
            .desk
            .assistant()
            .is_some_and(|assistant| assistant.notices().is_waking());
        self.busy
            .set(*self.running || waking || self.runs(ade_thread::Kind::Agent));
        let asked: Vec<u64> = self
            .desk
            .questions()
            .iter()
            .map(|survey| survey.id())
            .collect();
        if asked != self.asked {
            self.asks.track(self.desk.questions());
            self.asked = asked;
        }
    }

    pub(crate) fn stage(&self) -> Option<&Stage> {
        self.desk.assistant()?.machine().and_then(Stage::of)
    }

    fn computer(&self) -> Option<&Computer> {
        self.stage().map(Stage::computer)
    }

    pub(crate) fn machine_stands(&mut self, standing: ade_computer::Status) -> bool {
        let was_shown = self.machine.is_shown();
        self.machine.stands(standing);
        !was_shown && self.machine.is_shown()
    }

    fn drove(&mut self) {
        self.driving = false;
        self.driving();
    }

    fn driving(&mut self) {
        if self.driving || self.pending_input.is_empty() {
            skip_view();
            return;
        }

        let Some(computer) = self.computer().cloned() else {
            self.pending_input.clear();
            skip_view();
            return;
        };
        self.driving = true;
        let pending_input: Vec<MachineInput> = self.pending_input.drain(..).collect();
        let thread = self.desk.thread().id().to_owned();
        spawn_blocking(
            move || {
                for input in &pending_input {
                    apply_input(&computer, input);
                }
            },
            given(move |project, (): ()| project.with_runner(&thread, Runner::drove)),
        );
    }

    fn watch(&self) {
        let Some(assistant) = self.desk.assistant() else {
            return;
        };
        let thread = self.desk.thread().id().to_owned();
        if let Some(crew) = assistant.subagents() {
            let notify = self.handle.clone();
            let thread = thread.clone();
            let watching = Arc::clone(&self.watching);
            crew.watch(move |job| {
                if *watching.lock() != Some(job) {
                    return;
                }
                let thread = thread.clone();
                notify.reach(move |project| project.agent_said(&thread));
            });
        }

        let notify = self.handle.clone();
        let canvas = self.machine.canvas();
        let Some(stage) = self.stage() else {
            return;
        };
        let staging = notify.clone();
        let staged = thread.clone();
        stage.apps().watch(move || {
            let thread = staged.clone();
            staging.say(move |project| project.staged(&thread));
        });
        let browsing = notify.clone();
        let browsed = thread.clone();
        stage.browser().watch(move || {
            let thread = browsed.clone();
            browsing.say(move |project| project.browsed(&thread));
        });
        let computer = stage.computer();
        computer.watch(move |screen| {
            let thread = thread.clone();
            match screen {
                Event::Frame(frame) => {
                    if canvas.show(frame) {
                        notify.say(move |project| {
                            project.with_runner(&thread, |runner| runner.machine.light());
                        });
                    }
                }
                Event::Status(standing) => notify.say(move |project| {
                    project.machine_stands(&thread, standing);
                }),
                Event::Disconnected => {
                    notify.say(move |project| {
                        project.with_runner(&thread, |runner| runner.machine.lost())
                    });
                }
            }
        });
    }
}

fn apply_input(computer: &Computer, input: &MachineInput) {
    match input.touch() {
        Some(touch) => computer.turns().person(touch),
        None if computer.turns().is_agents() => return,
        None => {}
    }
    let done = match input {
        MachineInput::PointerMove(x, y) => computer.move_to(*x, *y),
        MachineInput::PointerPress {
            button,
            at,
            modifiers,
        } => computer
            .hold_modifiers(*modifiers)
            .and_then(|()| computer.press(*button, Some(*at))),
        MachineInput::PointerRelease { button, at } => computer
            .release(*button, Some(*at))
            .and_then(|()| computer.hold_modifiers(Modifiers::NONE)),
        MachineInput::Scroll { at, across, down } => {
            computer.scroll(*across, *down, Modifiers::NONE, Some(*at))
        }
        MachineInput::Key(chord) => computer.key(*chord),
        MachineInput::Text(text) => computer.type_text(text),
    };
    if let Err(error) = done {
        tracing::debug!(%error, "computer action failed");
    }
}

impl std::fmt::Debug for Runner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Runner")
            .field("root", &self.root)
            .field("running", &self.is_running())
            .finish_non_exhaustive()
    }
}
