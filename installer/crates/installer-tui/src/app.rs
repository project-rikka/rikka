use installer_core::{
    Answers, Disk, Filesystem, Problem, Restored, Start, Step, Storage, Topic, validate,
    validate_step,
};
use installer_sys::{Environment, Event};

use crate::{
    dialog::PartitionDialog,
    editor::{self, Command},
    form::{ButtonId, Field, FieldId, Form, Tone},
    glyphs::Glyphs,
    overlay::{Confirm, Decision, Menu, Notice, Overlay, Picker},
    progress::InstallView,
    screen,
    theme::Theme,
};

fn var(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Quit,
    Reboot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reading {
    Idle,
    Requested,
    Running,
}

#[derive(Debug)]
pub struct App {
    answers: Answers,
    environment: Environment,
    timezones: Vec<String>,
    step: Step,
    form: Form,
    problems: Vec<Problem>,
    all_problems: Vec<Problem>,
    attempted: bool,
    summary_scroll: usize,
    overlay: Option<Overlay>,
    install: InstallView,
    theme: Theme,
    glyphs: Glyphs,
    outcome: Option<Outcome>,
    start_requested: bool,
    reading: Reading,
}

impl App {
    #[must_use]
    pub fn new(environment: Environment, disks: Vec<Disk>, timezones: Vec<String>) -> Self {
        let mut answers = Answers {
            release: environment.release.clone(),
            timezone: environment.timezone.clone(),
            gpus: environment.gpus.clone(),
            storage: Storage::new(disks),
            ..Answers::default()
        };
        if let Ok(catalog) = &environment.catalog {
            answers.offer(catalog.clone());
        }
        answers.nvidia = answers.nvidia_offer().is_some();
        answers.allow_unfree = answers.nvidia;
        let mut app = Self {
            form: screen::build(Step::Restore, &answers, &timezones),
            answers,
            environment,
            timezones,
            step: Step::Restore,
            problems: Vec::new(),
            all_problems: Vec::new(),
            attempted: false,
            summary_scroll: 0,
            overlay: None,
            install: InstallView::default(),
            theme: Theme::for_terminal(&var("COLORTERM"), &var("TERM")),
            glyphs: Glyphs::for_terminal(&var("TERM"), &var("LANG")),
            outcome: None,
            start_requested: false,
            reading: Reading::Idle,
        };
        app.refresh();
        app
    }

    #[must_use]
    pub fn plain(mut self) -> Self {
        self.glyphs = Glyphs::ascii();
        self.theme = Theme::console();
        self
    }

    #[must_use]
    pub(crate) fn answers(&self) -> &Answers {
        &self.answers
    }

    #[must_use]
    pub(crate) fn environment(&self) -> &Environment {
        &self.environment
    }

    #[must_use]
    pub(crate) fn step(&self) -> Step {
        self.step
    }

    #[must_use]
    pub(crate) fn form(&self) -> &Form {
        &self.form
    }

    #[must_use]
    pub(crate) fn overlay(&self) -> Option<&Overlay> {
        self.overlay.as_ref()
    }

    #[must_use]
    pub fn install(&self) -> &InstallView {
        &self.install
    }

    #[must_use]
    pub(crate) fn theme(&self) -> &Theme {
        &self.theme
    }

    #[must_use]
    pub(crate) fn glyphs(&self) -> &Glyphs {
        &self.glyphs
    }

    #[must_use]
    pub(crate) fn outcome(&self) -> Option<Outcome> {
        self.outcome
    }

    #[must_use]
    pub(crate) fn all_problems(&self) -> &[Problem] {
        &self.all_problems
    }

    fn revalidate(&mut self) {
        self.problems = validate_step(&self.answers, self.step);
        self.all_problems = validate(&self.answers);
    }

    #[must_use]
    pub(crate) fn errors(&self) -> Vec<(FieldId, String)> {
        if !self.attempted {
            return Vec::new();
        }
        self.problems
            .iter()
            .filter_map(|problem| {
                let field = screen::field_for(problem.topic)?;
                self.form
                    .get(field)
                    .map(|_| (field, problem.message.clone()))
            })
            .collect()
    }

    #[must_use]
    pub(crate) fn detail(&self) -> Vec<(String, Tone)> {
        if self.reading != Reading::Idle {
            return vec![("Reading…".to_owned(), Tone::Plain)];
        }
        let tone = match self.attempted {
            true => Tone::Danger,
            false => Tone::Warning,
        };
        let mut lines = screen::detail(self.step, &self.answers);
        for problem in &self.problems {
            let placed = screen::field_for(problem.topic)
                .is_some_and(|field| self.form.get(field).is_some());
            if !placed {
                lines.push((problem.message.clone(), tone));
            }
        }
        lines
    }

    #[must_use]
    pub(crate) fn summary_scroll(&self) -> usize {
        self.summary_scroll
    }

    pub(crate) fn scroll_summary(&mut self, delta: isize) {
        self.summary_scroll = self.summary_scroll.saturating_add_signed(delta);
    }

    pub(crate) fn clamp_summary(&mut self, lines: usize, height: usize) {
        self.summary_scroll = self.summary_scroll.min(lines.saturating_sub(height));
    }

    pub(crate) fn apply(&mut self, event: Event) {
        self.install.apply(event);
        self.refresh();
    }

    pub(crate) fn tick(&mut self) {
        self.install.tick();
    }

    pub(crate) fn take_start_request(&mut self) -> bool {
        std::mem::take(&mut self.start_requested)
    }

    pub(crate) fn take_restore_request(&mut self) -> bool {
        if self.reading != Reading::Requested {
            return false;
        }
        self.reading = Reading::Running;
        true
    }

    pub(crate) fn is_reading(&self) -> bool {
        self.reading != Reading::Idle
    }

    pub(crate) fn restore_read(&mut self, read: Result<Restored, String>) {
        self.reading = Reading::Idle;
        match read.and_then(|restored| {
            restored
                .prefill(&mut self.answers)
                .map_err(|error| error.to_string())?;
            Ok(restored)
        }) {
            Ok(restored) => {
                self.answers.restored = Some(restored);
                self.answers.restore_problem = None;
                self.advance();
            }
            Err(problem) => {
                self.answers.restore_problem = Some(problem);
                self.revalidate();
            }
        }
    }

    pub(crate) fn quit(&mut self, outcome: Outcome) {
        self.outcome = Some(outcome);
    }

    pub(crate) fn install_mut(&mut self) -> &mut InstallView {
        &mut self.install
    }

    pub(crate) fn form_mut(&mut self) -> &mut Form {
        &mut self.form
    }

    pub(crate) fn show(&mut self, overlay: Overlay) {
        self.overlay = Some(overlay);
    }

    pub(crate) fn dismiss(&mut self) {
        self.overlay = None;
    }

    pub(crate) fn overlay_mut(&mut self) -> Option<&mut Overlay> {
        self.overlay.as_mut()
    }

    pub(crate) fn refresh(&mut self) {
        if self.step == Step::Install {
            let buttons = self.install_buttons();
            if buttons != self.form.buttons() {
                self.form = Form::new(Vec::new(), buttons);
            }
            return;
        }
        screen::commit(self.step, &self.form, &mut self.answers, &self.timezones);
        let mut rebuilt = screen::build(self.step, &self.answers, &self.timezones);
        if rebuilt.shape() != self.form.shape() {
            rebuilt.carry_from(&self.form);
            self.form = rebuilt;
        }
        self.revalidate();
    }

    fn install_buttons(&self) -> Vec<ButtonId> {
        match self.install.outcome() {
            None => Vec::new(),
            Some(Ok(())) => vec![ButtonId::Quit, ButtonId::Reboot],
            Some(Err(_)) => vec![ButtonId::Quit],
        }
    }

    pub(crate) fn open_picker(&mut self, id: FieldId) {
        let Some(Field::Dropdown {
            label,
            options,
            index,
            ..
        }) = self.form.get(id)
        else {
            return;
        };
        self.show(Overlay::Picker(Picker::new(
            id,
            *label,
            options.clone(),
            *index,
        )));
    }

    pub(crate) fn take_pick(&mut self, field: FieldId, chosen: usize) {
        self.dismiss();
        self.form.choose(field, chosen);
        self.form.focus_onward();
        self.refresh();
    }

    pub(crate) fn advance(&mut self) {
        if self.step == Step::Install {
            return;
        }
        self.refresh();
        if let Some(first) = self.problems.first() {
            self.attempted = true;
            match screen::field_for(first.topic) {
                Some(field) => {
                    self.form.focus_field(field);
                }
                None if first.topic == Topic::Layout => {
                    self.form.focus_field(FieldId::Partitions);
                }
                None => {}
            }
            return;
        }
        if self.step == Step::Restore
            && self.answers.start != Start::Fresh
            && self.answers.restored.is_none()
        {
            self.reading = Reading::Requested;
            return;
        }

        if self.step == Step::Summary {
            let confirm = Confirm::new(
                "Begin the install",
                self.destruction(),
                Decision::BeginInstall,
            );
            self.show(Overlay::Confirm(confirm));
            return;
        }

        if let Some(next) = self.step.next() {
            self.enter(next);
        }
    }

    pub(crate) fn retreat(&mut self) {
        if self.step == Step::POINT_OF_NO_RETURN {
            return;
        }
        self.refresh();
        if let Some(previous) = self.step.previous() {
            self.enter(previous);
        }
    }

    pub(crate) fn begin_install(&mut self) {
        self.enter(Step::Install);
        self.start_requested = true;
    }

    fn enter(&mut self, step: Step) {
        self.step = step;
        self.attempted = false;
        self.summary_scroll = 0;
        self.form = screen::build(step, &self.answers, &self.timezones);
        screen::commit(self.step, &self.form, &mut self.answers, &self.timezones);
        self.revalidate();
    }

    fn destruction(&self) -> Vec<String> {
        let mut lines: Vec<String> = match self.answers.storage.layout() {
            Ok(layout) => layout
                .changes()
                .iter()
                .filter(|change| change.destroys())
                .map(ToString::to_string)
                .collect(),
            Err(error) => vec![error.to_string()],
        };
        match lines.is_empty() {
            true => lines.push("No existing data is erased.".to_owned()),
            false => lines.push("Whatever these hold is lost.".to_owned()),
        }
        if !self.environment.mode.is_live() {
            lines.push(String::new());
            lines.push("Nothing is run in this mode; commands are only shown.".to_owned());
        }
        lines
    }

    fn editor_row(&self) -> Option<editor::Row> {
        let rows = editor::rows(&self.answers.storage.manual);
        rows.get(self.form.index(FieldId::Partitions)).copied()
    }

    pub(crate) fn open_editor_menu(&mut self) {
        let Some(row) = self.editor_row() else {
            return;
        };
        let offer = editor::offer(&self.answers.storage.manual, row);
        self.show(Overlay::Menu(Menu::new(
            offer.title,
            offer.commands,
            offer.refusal,
        )));
    }

    pub(crate) fn remove_at_cursor(&mut self) {
        let Some(row) = self.editor_row() else {
            return;
        };
        if let Some((disk, number)) = editor::partition_at(&self.answers.storage.manual, row) {
            self.run(Command::Delete { disk, number });
        }
    }

    pub(crate) fn run(&mut self, command: Command) {
        self.dismiss();
        let layout = &mut self.answers.storage.manual;
        let done = match command {
            Command::Create { disk, free } => {
                let dialog = PartitionDialog::create(layout, disk, free);
                return self.show(Overlay::Partition(Box::new(dialog)));
            }
            Command::Edit { disk, number } => {
                if let Some(dialog) = PartitionDialog::edit(layout, disk, number) {
                    self.show(Overlay::Partition(Box::new(dialog)));
                }
                return;
            }
            Command::InstallHere { disk, free } => {
                layout.install_into(disk, free, Filesystem::Btrfs, false)
            }
            Command::Delete { disk, number } => layout.delete(disk, number),
            Command::UseWhole { disk } => layout.suggest(disk, Filesystem::Btrfs, false),
            Command::Wipe { disk } => layout.wipe(disk),
            Command::Revert { disk } => layout.revert(disk),
        };
        match done {
            Ok(()) => self.refresh(),
            Err(error) => self.show(Overlay::Notice(Notice {
                title: command.label().trim_end_matches('…').to_owned(),
                body: vec![error.to_string()],
            })),
        }
    }

    pub(crate) fn apply_dialog(&mut self) {
        let Some(Overlay::Partition(dialog)) = &mut self.overlay else {
            return;
        };
        if dialog.apply(&mut self.answers.storage.manual) {
            self.dismiss();
            self.refresh();
        }
    }
}
