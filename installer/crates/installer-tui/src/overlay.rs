use installer_core::subsequence;

use crate::{
    dialog::PartitionDialog,
    editor::Command,
    form::{Choice, FieldId},
};

#[derive(Debug)]
pub(crate) enum Overlay {
    Picker(Picker),
    Confirm(Confirm),
    Menu(Menu),
    Partition(Box<PartitionDialog>),
    Notice(Notice),
    Help,
}

#[derive(Debug)]
pub(crate) struct Picker {
    pub(crate) field: FieldId,
    pub(crate) title: String,
    pub(crate) query: String,
    options: Vec<Choice>,
    shown: Vec<usize>,
    cursor: usize,
}

impl Picker {
    #[must_use]
    pub(crate) fn new(
        field: FieldId,
        title: impl Into<String>,
        options: Vec<Choice>,
        selected: usize,
    ) -> Self {
        let shown = (0..options.len()).collect();
        Self {
            field,
            title: title.into(),
            query: String::new(),
            options,
            shown,
            cursor: selected,
        }
    }

    pub(crate) fn shown(&self) -> impl Iterator<Item = (usize, &Choice)> {
        self.shown
            .iter()
            .map(|index| (*index, &self.options[*index]))
    }

    #[must_use]
    pub(crate) fn len(&self) -> usize {
        self.shown.len()
    }

    #[must_use]
    pub(crate) fn total(&self) -> usize {
        self.options.len()
    }

    #[must_use]
    pub(crate) fn row(&self) -> usize {
        self.shown
            .iter()
            .position(|index| *index == self.cursor)
            .unwrap_or_default()
    }

    #[must_use]
    pub(crate) fn selected(&self) -> Option<usize> {
        self.shown.contains(&self.cursor).then_some(self.cursor)
    }

    pub(crate) fn move_by(&mut self, delta: isize) {
        if self.shown.is_empty() {
            return;
        }
        let len = self.shown.len() as isize;
        let row = (self.row() as isize + delta).clamp(0, len - 1);
        self.cursor = self.shown[row as usize];
    }

    pub(crate) fn push(&mut self, ch: char) {
        self.query.push(ch);
        self.refilter();
    }

    pub(crate) fn pop(&mut self) {
        self.query.pop();
        self.refilter();
    }

    fn refilter(&mut self) {
        self.shown = self
            .options
            .iter()
            .enumerate()
            .filter(|(_, choice)| subsequence(&choice.label, &self.query))
            .map(|(index, _)| index)
            .collect();
        if !self.shown.contains(&self.cursor) {
            self.cursor = self.shown.first().copied().unwrap_or_default();
        }
    }
}

#[derive(Debug)]
pub(crate) struct Confirm {
    pub(crate) title: String,
    pub(crate) body: Vec<String>,
    pub(crate) action: Decision,
    pub(crate) yes: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    BeginInstall,
    Quit,
}

impl Confirm {
    #[must_use]
    pub(crate) fn new(title: impl Into<String>, body: Vec<String>, action: Decision) -> Self {
        Self {
            title: title.into(),
            body,
            action,
            yes: false,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Menu {
    pub(crate) title: String,
    pub(crate) commands: Vec<Command>,
    pub(crate) refusal: Option<String>,
    pub(crate) cursor: usize,
}

impl Menu {
    #[must_use]
    pub(crate) fn new(title: String, commands: Vec<Command>, refusal: Option<String>) -> Self {
        Self {
            title,
            commands,
            refusal,
            cursor: 0,
        }
    }

    pub(crate) fn move_by(&mut self, delta: isize) {
        let last = self.commands.len().saturating_sub(1) as isize;
        self.cursor = (self.cursor as isize + delta).clamp(0, last) as usize;
    }

    #[must_use]
    pub(crate) fn chosen(&self) -> Option<Command> {
        self.commands.get(self.cursor).copied()
    }
}

#[derive(Debug)]
pub(crate) struct Notice {
    pub(crate) title: String,
    pub(crate) body: Vec<String>,
}
