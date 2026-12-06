mod key;

use std::borrow::Cow;

use installer_core::{Secret, byte_index};

pub(crate) use key::Action;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FieldId {
    Start,
    BackupPath,
    BackupPassphrase,
    Repository,
    Locale,
    EnglishMessages,
    Keyboard,
    InputMethod(usize),
    Timezone,
    Method,
    Disk,
    Filesystem,
    Encrypt,
    Passphrase,
    PassphraseConfirm,
    Zram,
    Partitions,
    Hostname,
    Username,
    FullName,
    Password,
    PasswordConfirm,
    SetRootPassword,
    RootPassword,
    RootPasswordConfirm,
    AllowUnfree,
    OpenSsh,
    SshPasswordAuth,
    Nvidia,
    SudoRs,
    App(usize),
    Size,
    Content,
    MountPoint,
    Encrypted,
    Compress,
    Subvolumes,
    SubvolumeName(usize),
    SubvolumeMount(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ButtonId {
    Back,
    Next,
    Install,
    Reboot,
    Quit,
    Cancel,
    Apply,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ButtonTone {
    Plain,
    Primary,
    Danger,
}

impl ButtonId {
    #[must_use]
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Back => "Back",
            Self::Next => "Next",
            Self::Install => "Install",
            Self::Reboot => "Reboot",
            Self::Quit => "Quit",
            Self::Cancel => "Cancel",
            Self::Apply => "OK",
        }
    }

    #[must_use]
    pub(crate) fn tone(self) -> ButtonTone {
        match self {
            Self::Next | Self::Apply | Self::Reboot => ButtonTone::Primary,
            Self::Install => ButtonTone::Danger,
            Self::Back | Self::Quit | Self::Cancel => ButtonTone::Plain,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Choice {
    pub(crate) label: String,
    pub(crate) note: String,
}

impl Choice {
    #[must_use]
    pub(crate) fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            note: String::new(),
        }
    }

    #[must_use]
    pub(crate) fn with_note(label: impl Into<String>, note: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            note: note.into(),
        }
    }
}

#[derive(Debug)]
pub(crate) enum TextValue {
    Plain(String),
    Hidden(Secret),
}

impl TextValue {
    #[must_use]
    pub(crate) fn as_str(&self) -> &str {
        match self {
            Self::Plain(text) => text,
            Self::Hidden(secret) => secret.as_str(),
        }
    }

    #[must_use]
    pub(crate) fn chars(&self) -> usize {
        match self {
            Self::Plain(text) => text.chars().count(),
            Self::Hidden(secret) => secret.chars(),
        }
    }

    fn insert(&mut self, at: usize, ch: char) -> bool {
        match self {
            Self::Plain(text) => {
                text.insert(byte_index(text, at), ch);
                true
            }
            Self::Hidden(secret) => secret.insert(at, ch),
        }
    }

    fn remove_before(&mut self, at: usize) {
        match self {
            Self::Plain(text) => {
                if at > 0 {
                    text.remove(byte_index(text, at - 1));
                }
            }
            Self::Hidden(secret) => secret.remove_before(at),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tone {
    Plain,
    Warning,
    Danger,
}

#[derive(Debug)]
pub(crate) enum Field {
    Text {
        id: FieldId,
        label: Cow<'static, str>,
        placeholder: String,
        value: TextValue,
        cursor: usize,
    },
    Radio {
        id: FieldId,
        label: &'static str,
        options: Vec<Choice>,
        index: usize,
    },
    Checkbox {
        id: FieldId,
        label: Cow<'static, str>,
        on: bool,
    },
    Dropdown {
        id: FieldId,
        label: &'static str,
        options: Vec<Choice>,
        index: usize,
    },
    List {
        id: FieldId,
        label: &'static str,
        rows: Vec<Choice>,
        index: usize,
    },
    Editor {
        id: FieldId,
        rows: usize,
        cursor: usize,
    },
}

impl Field {
    #[must_use]
    pub(crate) fn text(
        id: FieldId,
        label: impl Into<Cow<'static, str>>,
        value: impl Into<String>,
    ) -> Self {
        let value = TextValue::Plain(value.into());
        Self::Text {
            id,
            label: label.into(),
            placeholder: String::new(),
            cursor: value.chars(),
            value,
        }
    }

    #[must_use]
    pub(crate) fn secret(id: FieldId, label: &'static str, value: Secret) -> Self {
        let cursor = value.chars();
        Self::Text {
            id,
            label: label.into(),
            placeholder: String::new(),
            value: TextValue::Hidden(value),
            cursor,
        }
    }

    #[must_use]
    pub(crate) fn radio(
        id: FieldId,
        label: &'static str,
        options: Vec<Choice>,
        index: usize,
    ) -> Self {
        Self::Radio {
            id,
            label,
            index: index.min(options.len().saturating_sub(1)),
            options,
        }
    }

    #[must_use]
    pub(crate) fn checkbox(id: FieldId, label: impl Into<Cow<'static, str>>, on: bool) -> Self {
        Self::Checkbox {
            id,
            label: label.into(),
            on,
        }
    }

    #[must_use]
    pub(crate) fn dropdown(
        id: FieldId,
        label: &'static str,
        options: Vec<Choice>,
        index: usize,
    ) -> Self {
        Self::Dropdown {
            id,
            label,
            index: index.min(options.len().saturating_sub(1)),
            options,
        }
    }

    #[must_use]
    pub(crate) fn list(id: FieldId, label: &'static str, rows: Vec<Choice>, index: usize) -> Self {
        Self::List {
            id,
            label,
            index: index.min(rows.len().saturating_sub(1)),
            rows,
        }
    }

    #[must_use]
    pub(crate) fn editor(id: FieldId, rows: usize, cursor: usize) -> Self {
        Self::Editor {
            id,
            rows,
            cursor: cursor.min(rows.saturating_sub(1)),
        }
    }

    #[must_use]
    pub(crate) fn placeholder(mut self, text: impl Into<String>) -> Self {
        if let Self::Text { placeholder, .. } = &mut self {
            *placeholder = text.into();
        }
        self
    }

    #[must_use]
    pub(crate) fn id(&self) -> FieldId {
        match self {
            Self::Text { id, .. }
            | Self::Radio { id, .. }
            | Self::Checkbox { id, .. }
            | Self::Dropdown { id, .. }
            | Self::List { id, .. }
            | Self::Editor { id, .. } => *id,
        }
    }

    fn rows(&self) -> usize {
        match self {
            Self::List { rows, .. } => rows.len(),
            Self::Editor { rows, .. } => *rows,
            Self::Radio { options, .. } | Self::Dropdown { options, .. } => options.len(),
            Self::Text { .. } | Self::Checkbox { .. } => 0,
        }
    }

    fn carry(&mut self, old: &Field) {
        match (self, old) {
            (Self::Editor { cursor, rows, .. }, Self::Editor { cursor: kept, .. }) => {
                *cursor = (*kept).min(rows.saturating_sub(1));
            }
            (
                Self::Text { cursor, value, .. },
                Self::Text {
                    cursor: kept,
                    value: old_value,
                    ..
                },
            ) if value.as_str() == old_value.as_str() => *cursor = *kept,
            _ => {}
        }
    }
}

fn wrap(index: usize, delta: isize, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    let len = len as isize;
    ((index as isize + delta).rem_euclid(len)) as usize
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Focus {
    Field(usize),
    Button(ButtonId),
}

#[derive(Debug)]
pub(crate) struct Form {
    fields: Vec<Field>,
    buttons: Vec<ButtonId>,
    focus: usize,
}

impl Form {
    #[must_use]
    pub(crate) fn new(fields: Vec<Field>, buttons: Vec<ButtonId>) -> Self {
        let focus = match fields.is_empty() {
            true => buttons.len().saturating_sub(1),
            false => 0,
        };
        Self {
            fields,
            buttons,
            focus,
        }
    }

    #[must_use]
    pub(crate) fn fields(&self) -> &[Field] {
        &self.fields
    }

    #[must_use]
    pub(crate) fn buttons(&self) -> &[ButtonId] {
        &self.buttons
    }

    #[must_use]
    pub(crate) fn focus(&self) -> Option<Focus> {
        if self.focus < self.fields.len() {
            return Some(Focus::Field(self.focus));
        }
        self.buttons
            .get(self.focus - self.fields.len())
            .map(|id| Focus::Button(*id))
    }

    #[must_use]
    pub(crate) fn focused(&self) -> Option<&Field> {
        self.fields.get(self.focus)
    }

    #[must_use]
    pub(crate) fn is_focused(&self, id: FieldId) -> bool {
        self.focused().is_some_and(|field| field.id() == id)
    }

    pub(crate) fn focus_field(&mut self, id: FieldId) -> bool {
        match self.fields.iter().position(|field| field.id() == id) {
            Some(index) => {
                self.focus = index;
                true
            }
            None => false,
        }
    }

    pub(crate) fn focus_button(&mut self, id: ButtonId) {
        if let Some(index) = self.buttons.iter().position(|button| *button == id) {
            self.focus = self.fields.len() + index;
        }
    }

    pub(crate) fn focus_onward(&mut self) {
        if self.focus + 1 < self.fields.len() {
            self.focus += 1;
            return;
        }
        let primary = self
            .buttons
            .iter()
            .rposition(|id| id.tone() != ButtonTone::Plain)
            .unwrap_or(self.buttons.len().saturating_sub(1));
        self.focus = self.fields.len() + primary;
    }

    pub(crate) fn step_focus(&mut self, delta: isize) {
        self.focus = wrap(self.focus, delta, self.fields.len() + self.buttons.len());
    }

    #[must_use]
    pub(crate) fn shape(&self) -> Vec<(FieldId, usize)> {
        self.fields
            .iter()
            .map(|field| (field.id(), field.rows()))
            .collect()
    }

    pub(crate) fn carry_from(&mut self, old: &Form) {
        for field in &mut self.fields {
            if let Some(kept) = old.get(field.id()) {
                field.carry(kept);
            }
        }
        match old.focus() {
            Some(Focus::Field(index)) if self.focus_field(old.fields[index].id()) => {}
            Some(Focus::Button(id)) if self.buttons.contains(&id) => self.focus_button(id),
            _ => {
                self.focus = old
                    .focus
                    .min((self.fields.len() + self.buttons.len()).saturating_sub(1));
            }
        }
    }

    #[must_use]
    pub(crate) fn get(&self, id: FieldId) -> Option<&Field> {
        self.fields.iter().find(|field| field.id() == id)
    }

    pub(crate) fn get_mut(&mut self, id: FieldId) -> Option<&mut Field> {
        self.fields.iter_mut().find(|field| field.id() == id)
    }

    #[must_use]
    pub(crate) fn value(&self, id: FieldId) -> &str {
        match self.get(id) {
            Some(Field::Text { value, .. }) => value.as_str(),
            _ => "",
        }
    }

    #[must_use]
    pub(crate) fn secret(&self, id: FieldId) -> Secret {
        match self.get(id) {
            Some(Field::Text {
                value: TextValue::Hidden(secret),
                ..
            }) => secret.clone(),
            _ => Secret::new(),
        }
    }

    #[must_use]
    pub(crate) fn index(&self, id: FieldId) -> usize {
        match self.get(id) {
            Some(
                Field::Radio { index, .. }
                | Field::Dropdown { index, .. }
                | Field::List { index, .. },
            ) => *index,
            Some(Field::Editor { cursor, .. }) => *cursor,
            _ => 0,
        }
    }

    #[must_use]
    pub(crate) fn is_checked(&self, id: FieldId) -> bool {
        matches!(self.get(id), Some(Field::Checkbox { on: true, .. }))
    }

    #[must_use]
    pub(crate) fn on_or(&self, id: FieldId, fallback: bool) -> bool {
        match self.get(id) {
            Some(Field::Checkbox { on, .. }) => *on,
            _ => fallback,
        }
    }

    pub(crate) fn choose(&mut self, id: FieldId, chosen: usize) {
        if let Some(Field::Dropdown { index, options, .. }) = self.get_mut(id) {
            *index = chosen.min(options.len().saturating_sub(1));
        }
    }
}
