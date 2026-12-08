use std::sync::Arc;

use futures_util::StreamExt;
use installer_core::{
    Answers, Filesystem, KEYBOARDS, LOCALES, Layout, Method, Problem, Restored, Start, Step, Topic,
    offered_input_methods, validate, validate_step,
};
use installer_sys::{
    Blocker, Command, Event, FoundBackup, Host, Machine, Mode, find_backups, install,
};
use rikka_app::prelude::*;
use rikka_languages::Language;
use rikka_network::State as NetworkState;

use crate::forms::Forms;
use crate::keyboard;
use crate::link::Link;
use crate::partitions::{self, Command as PartitionCommand, PartitionDialog, Ran};
use crate::progress::{Outcome, Progress, Transcript};
use crate::restoring::{Restoring, Search};

const EVENT_BATCH: usize = 256;

#[derive(Debug)]
pub(crate) enum Phase {
    Probing,
    Unavailable(String),
    Blocked(Vec<Blocker>),
    Ready,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Power {
    Reboot,
    PowerOff,
}

#[derive(State)]
pub(crate) struct Installer {
    host: Option<Arc<dyn Host>>,
    mode: Mode,
    phase: Phase,
    machine: Option<Machine>,
    answers: Answers,
    step: Step,
    attempted: bool,
    forms: Forms,
    restoring: Restoring,
    link: Link,
    dialog: Option<Box<PartitionDialog>>,
    refusal: Option<installer_core::LayoutError>,
    confirming: bool,
    progress: Progress,
    log_shown: bool,
    keyboard_trouble: Option<String>,
    width: f32,
}

impl Installer {
    pub(crate) fn new(host: Result<Arc<dyn Host>, String>, mode: Mode) -> Installer {
        let answers = Answers::default();
        let forms = Forms::new(&answers);
        let (host, phase) = match host {
            Ok(host) => (Some(host), Phase::Probing),
            Err(reason) => (None, Phase::Unavailable(reason)),
        };
        Installer {
            host,
            mode,
            phase,
            machine: None,
            answers,
            step: Step::Welcome,
            attempted: false,
            forms,
            restoring: Restoring::default(),
            link: Link::new(),
            dialog: None,
            refusal: None,
            confirming: false,
            progress: Progress::default(),
            log_shown: false,
            keyboard_trouble: None,
            width: 0.0,
        }
    }

    pub(crate) fn start(&mut self) {
        let Some(host) = self.host.clone() else {
            return;
        };
        self.link.start(self.mode);
        self.sync_online();
        spawn_blocking(
            move || Machine::probe(host.as_ref()).map_err(|error| error.to_string()),
            Installer::probed,
        );
    }

    fn probed(&mut self, probed: Result<Machine, String>) {
        motion::reshape();
        let machine = match probed {
            Ok(machine) => machine,
            Err(reason) => {
                self.phase = Phase::Unavailable(reason);
                return;
            }
        };
        let fatal: Vec<Blocker> = machine
            .environment
            .blockers()
            .into_iter()
            .filter(Blocker::is_fatal)
            .collect();
        self.answers = machine.answers();
        self.forms.load(&self.answers);
        self.machine = Some(machine);
        self.sync_online();
        self.phase = match fatal.is_empty() {
            true => Phase::Ready,
            false => Phase::Blocked(fatal),
        };
    }

    pub(crate) fn reshaped(&mut self, shape: rikka_app::WindowShape) {
        if (shape.size.width - self.width).abs() < 1.0 {
            skip_view();
            return;
        }
        self.width = shape.size.width;
    }

    pub(crate) fn close_requested(&mut self) {
        if self.mode.is_live() {
            skip_view();
            return;
        }
        request_window(WindowRequest::Close);
    }

    pub(crate) fn phase(&self) -> &Phase {
        &self.phase
    }

    pub(crate) fn mode(&self) -> Mode {
        self.mode
    }

    pub(crate) fn machine(&self) -> Option<&Machine> {
        self.machine.as_ref()
    }

    pub(crate) fn answers(&self) -> &Answers {
        &self.answers
    }

    pub(crate) fn step(&self) -> Step {
        self.step
    }

    pub(crate) fn forms(&self) -> &Forms {
        &self.forms
    }

    pub(crate) fn restoring(&self) -> &Restoring {
        &self.restoring
    }

    pub(crate) fn link(&self) -> &Link {
        &self.link
    }

    pub(crate) fn dialog(&self) -> Option<&PartitionDialog> {
        self.dialog.as_deref()
    }

    pub(crate) fn refusal(&self) -> Option<&installer_core::LayoutError> {
        self.refusal.as_ref()
    }

    pub(crate) fn is_confirming(&self) -> bool {
        self.confirming
    }

    pub(crate) fn progress(&self) -> &Progress {
        &self.progress
    }

    pub(crate) fn is_log_shown(&self) -> bool {
        self.log_shown || matches!(self.progress.outcome(), Some(Outcome::Failed(_)))
    }

    pub(crate) fn toggle_log(&mut self) {
        motion::reshape();
        self.log_shown = !self.log_shown;
    }

    pub(crate) fn keyboard_trouble(&self) -> Option<&str> {
        self.keyboard_trouble.as_deref()
    }

    pub(crate) fn width(&self) -> f32 {
        self.width
    }

    pub(crate) fn timezones(&self) -> &[String] {
        self.machine
            .as_ref()
            .map_or(&[], |machine| machine.timezones.as_slice())
    }

    pub(crate) fn problems(&self) -> Vec<Problem> {
        match self.attempted {
            true => validate_step(&self.answers, self.step),
            false => Vec::new(),
        }
    }

    pub(crate) fn problem_for(&self, topic: Topic) -> Option<Problem> {
        self.problems()
            .into_iter()
            .find(|problem| problem.topic == topic)
    }

    pub(crate) fn all_problems(&self) -> Vec<Problem> {
        validate(&self.answers)
    }

    pub(crate) fn is_installing(&self) -> bool {
        self.step == Step::Install && self.progress.outcome().is_none()
    }

    pub(crate) fn next(&mut self) {
        self.forms.commit(&mut self.answers);
        if self.step == Step::Install || self.restoring.reading {
            return;
        }
        if !validate_step(&self.answers, self.step).is_empty() {
            self.attempted = true;
            return;
        }
        if self.step == Step::Restore && self.answers.restored.is_none() {
            return self.read_restore();
        }
        if self.step == Step::Summary {
            self.confirming = true;
            return;
        }
        if let Some(next) = self.step.next(&self.answers) {
            self.enter(next);
        }
    }

    pub(crate) fn back(&mut self) {
        self.forms.commit(&mut self.answers);
        if self.step >= Step::POINT_OF_NO_RETURN {
            return;
        }
        if let Some(previous) = self.step.previous(&self.answers) {
            self.enter(previous);
        }
    }

    pub(crate) fn revisit(&mut self, step: Step) {
        self.forms.commit(&mut self.answers);
        if step < Step::POINT_OF_NO_RETURN && step.is_shown(&self.answers) {
            self.enter(step);
        }
    }

    fn enter(&mut self, step: Step) {
        self.step = step;
        self.attempted = false;
        if step == Step::Restore && self.answers.start == Start::Backup {
            self.search_backups();
        }
        if step == Step::Network {
            self.link.scan();
        }
    }

    pub(crate) fn typed(&mut self) {
        self.forms.commit(&mut self.answers);
        self.forms.named(&mut self.answers);
    }

    pub(crate) fn choose_locale(&mut self, index: usize) {
        let Some(locale) = LOCALES.get(index) else {
            return;
        };
        self.answers.choose_locale(locale);
        if let Some(language) = Language::lookup(&locale.language_tag()) {
            rikka_i18n::set_language(language.tag());
        }
        self.type_with_keyboard();
    }

    pub(crate) fn english_messages(&mut self, on: bool) {
        self.answers.english_messages = on;
    }

    pub(crate) fn choose_start(&mut self, start: Start) {
        if self.answers.start != start {
            self.answers.start = start;
            self.answers.restored = None;
            self.answers.restore_problem = None;
        }
    }

    pub(crate) fn search_backups(&mut self) {
        let (Some(host), Some(machine)) = (self.host.clone(), self.machine.as_ref()) else {
            return;
        };
        if self.restoring.search == Search::Searching {
            return;
        }
        self.restoring.search = Search::Searching;
        let disks = machine.disks.clone();
        spawn_blocking(
            move || find_backups(host.as_ref(), &disks),
            |installer: &mut Installer, found: Vec<FoundBackup>| {
                motion::reshape();
                if installer.answers.backup_path.is_empty()
                    && let Some(first) = found.first()
                {
                    installer.forms.backup_path.set_text(&first.path);
                    installer.answers.backup_path.clone_from(&first.path);
                }
                installer.restoring.search = Search::Found(found);
            },
        );
    }

    pub(crate) fn choose_backup(&mut self, index: usize) {
        let Some(found) = self.restoring.found().get(index) else {
            return;
        };
        let path = found.path.clone();
        self.forms.backup_path.set_text(&path);
        self.typed();
        self.answers.restored = None;
        self.answers.restore_problem = None;
    }

    pub(crate) fn restore_typed(&mut self) {
        self.typed();
        self.answers.restored = None;
        self.answers.restore_problem = None;
    }

    fn read_restore(&mut self) {
        let Some(host) = self.host.clone() else {
            return;
        };
        self.restoring.reading = true;
        let answers = self.answers.clone();
        spawn_blocking(
            move || installer_sys::read_restore(host.as_ref(), &answers),
            Installer::restore_read,
        );
    }

    fn restore_read(&mut self, read: Result<Restored, String>) {
        motion::reshape();
        self.restoring.reading = false;
        let prefilled = read.and_then(|restored| {
            restored
                .prefill(&mut self.answers)
                .map_err(|error| error.to_string())?;
            Ok(restored)
        });
        match prefilled {
            Ok(restored) => {
                self.answers.restored = Some(restored);
                self.answers.restore_problem = None;
                self.forms.load(&self.answers);
                self.type_with_keyboard();
                self.next();
            }
            Err(problem) => {
                self.answers.restore_problem = Some(problem);
                self.attempted = true;
            }
        }
    }

    pub(crate) fn network_changed(&mut self, state: NetworkState) {
        self.link.changed(state);
        self.sync_online();
    }

    pub(crate) fn network_unavailable(&mut self, reason: Option<String>) {
        self.link.unavailable(reason);
    }

    pub(crate) fn demo_joined(&mut self, id: String, refused: bool) {
        motion::reshape();
        self.link.demo_joined(id, refused);
        self.sync_online();
    }

    pub(crate) fn choose_network(&mut self, index: usize) {
        motion::reshape();
        self.link.choose(index);
    }

    pub(crate) fn join_network(&mut self) {
        self.link.join();
    }

    pub(crate) fn use_wireless(&mut self, on: bool) {
        self.link.use_wireless(on);
    }

    fn sync_online(&mut self) {
        self.answers.online = self.link.networks().online;
    }

    pub(crate) fn choose_keyboard(&mut self, index: usize) {
        if let Some(keyboard) = KEYBOARDS.get(index) {
            self.answers.keyboard = keyboard;
            self.type_with_keyboard();
        }
    }

    fn type_with_keyboard(&mut self) {
        if !self.mode.is_live() {
            return;
        }
        let chosen = self.answers.keyboard;
        spawn_blocking(
            move || keyboard::type_with(chosen),
            |installer: &mut Installer, typed: Result<(), String>| {
                installer.keyboard_trouble = typed.err();
            },
        );
    }

    pub(crate) fn choose_input_method(&mut self, index: usize, chosen: bool) {
        if let Some(addon) = offered_input_methods().nth(index) {
            self.answers.choose_input_method(addon, chosen);
        }
    }

    pub(crate) fn choose_timezone(&mut self, zone: String) {
        self.answers.timezone = zone;
    }

    pub(crate) fn choose_disk(&mut self, path: String) {
        motion::reshape();
        self.answers.storage.target = Some(path);
    }

    pub(crate) fn choose_method(&mut self, method: Method) {
        motion::reshape();
        self.answers.storage.method = method;
    }

    pub(crate) fn choose_filesystem(&mut self, filesystem: Filesystem) {
        self.answers.storage.filesystem = filesystem;
    }

    pub(crate) fn encrypt(&mut self, on: bool) {
        motion::reshape();
        self.answers.storage.encrypt = on;
    }

    pub(crate) fn zram(&mut self, on: bool) {
        self.answers.storage.zram = on;
    }

    pub(crate) fn partition(&mut self, command: PartitionCommand) {
        motion::reshape();
        self.refusal = None;
        match partitions::run(&mut self.answers.storage.manual, command) {
            Ok(Ran::Changed) => {}
            Ok(Ran::Opened(dialog)) => self.dialog = Some(dialog),
            Err(refusal) => self.refusal = Some(refusal),
        }
    }

    pub(crate) fn dialog_mut(&mut self) -> Option<&mut PartitionDialog> {
        self.dialog.as_deref_mut()
    }

    pub(crate) fn apply_dialog(&mut self) {
        let Some(dialog) = &mut self.dialog else {
            return;
        };
        if dialog.apply(&mut self.answers.storage.manual) {
            motion::reshape();
            self.dialog = None;
        }
    }

    pub(crate) fn close_dialog(&mut self) {
        self.dialog = None;
    }

    pub(crate) fn manual_layout(&self) -> &Layout {
        &self.answers.storage.manual
    }

    pub(crate) fn reveal(&mut self) {
        self.forms.revealed = !self.forms.revealed;
    }

    pub(crate) fn root_password(&mut self, on: bool) {
        motion::reshape();
        self.answers.set_root_password = on;
    }

    pub(crate) fn choose_app(&mut self, id: String, chosen: bool) {
        self.answers.choose_app(&id, chosen);
    }

    pub(crate) fn nvidia(&mut self, on: bool) {
        self.answers.nvidia = on;
        if on {
            self.answers.allow_unfree = true;
        }
    }

    pub(crate) fn unfree(&mut self, on: bool) {
        self.answers.allow_unfree = on;
    }

    pub(crate) fn openssh(&mut self, on: bool) {
        motion::reshape();
        self.answers.openssh = on;
    }

    pub(crate) fn ssh_passwords(&mut self, on: bool) {
        self.answers.ssh_password_auth = on;
    }

    pub(crate) fn sudo_rs(&mut self, on: bool) {
        self.answers.sudo_rs = on;
    }

    pub(crate) fn cancel_install(&mut self) {
        self.confirming = false;
    }

    pub(crate) fn begin_install(&mut self) {
        let Some(host) = self.host.clone() else {
            return;
        };
        self.forms.commit(&mut self.answers);
        if !validate(&self.answers).is_empty() {
            self.confirming = false;
            self.attempted = true;
            return;
        }
        motion::reshape();
        self.confirming = false;
        self.step = Step::Install;
        self.progress = Progress::default();
        let answers = self.answers.clone();
        let keeps_transcript = self.mode.is_live();
        let (sender, events) = futures_channel::mpsc::unbounded::<Event>();
        let spawned = std::thread::Builder::new()
            .name("rikka-installer-install".to_owned())
            .spawn(move || {
                let mut transcript = keeps_transcript.then(Transcript::create);
                install(host.as_ref(), &answers, &mut |event| {
                    if let Some(transcript) = &mut transcript {
                        transcript.record(&event);
                    }
                    if sender.unbounded_send(event).is_err() {
                        tracing::warn!("the installer window is gone; the install continues");
                    }
                });
            });
        if let Err(error) = spawned {
            self.progress
                .apply(Event::Failed(format!("cannot start the install: {error}")));
            return;
        }
        stream(events.ready_chunks(EVENT_BATCH), Installer::installed);
    }

    fn installed(&mut self, events: Vec<Event>) {
        let ended = events
            .iter()
            .any(|event| matches!(event, Event::Finished | Event::Failed(_)));
        for event in events {
            self.progress.apply(event);
        }
        if ended {
            motion::reshape();
            self.forms.wipe_secrets();
        }
    }

    pub(crate) fn retry(&mut self) {
        if matches!(self.progress.outcome(), Some(Outcome::Failed(_))) {
            self.progress = Progress::default();
            self.enter(Step::Summary);
        }
    }

    pub(crate) fn power(&mut self, power: Power) {
        let host = match (&self.host, self.mode) {
            (Some(host), Mode::Live) => host.clone(),
            _ => {
                request_window(WindowRequest::Close);
                return;
            }
        };
        let verb = match power {
            Power::Reboot => "reboot",
            Power::PowerOff => "poweroff",
        };
        spawn_blocking(
            move || host.run(&Command::new("systemctl").arg(verb)).map(drop),
            move |_: &mut Installer, done: installer_sys::Result<()>| {
                if let Err(error) = done {
                    tracing::error!("failed to {verb}: {error}");
                }
            },
        );
    }
}
