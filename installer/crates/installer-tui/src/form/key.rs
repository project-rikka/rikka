use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::{ButtonId, Field, FieldId, Focus, Form, wrap};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    None,
    Edited,
    Default,
    Cancel,
    Back,
    Press(ButtonId),
    Open(FieldId),
    Activate(FieldId),
    Remove(FieldId),
}

const PAGE: usize = 8;

impl Form {
    pub(crate) fn key(&mut self, key: KeyEvent) -> Action {
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        match key.code {
            KeyCode::Char('b' | 'B') if alt => return Action::Back,
            KeyCode::Char('n' | 'N') if alt => return Action::Default,
            KeyCode::Esc => return Action::Cancel,
            KeyCode::Tab => return self.moved(1),
            KeyCode::BackTab => return self.moved(-1),
            _ => {}
        }
        match self.focus() {
            Some(Focus::Button(id)) => self.button_key(id, key.code),
            Some(Focus::Field(index)) => self.field_key(index, key),
            None if key.code == KeyCode::Enter => Action::Default,
            None => Action::None,
        }
    }

    fn moved(&mut self, delta: isize) -> Action {
        self.step_focus(delta);
        Action::None
    }

    fn button_key(&mut self, id: ButtonId, code: KeyCode) -> Action {
        match code {
            KeyCode::Enter | KeyCode::Char(' ') => Action::Press(id),
            KeyCode::Left | KeyCode::Up => self.moved(-1),
            KeyCode::Right | KeyCode::Down => self.moved(1),
            _ => Action::None,
        }
    }

    fn field_key(&mut self, index: usize, key: KeyEvent) -> Action {
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        let field = &mut self.fields[index];
        let id = field.id();
        let outcome = match field {
            Field::Text { value, cursor, .. } => match key.code {
                KeyCode::Enter => Outcome::Act(Action::Default),
                KeyCode::Up => Outcome::Leave(-1),
                KeyCode::Down => Outcome::Leave(1),
                KeyCode::Left => {
                    *cursor = cursor.saturating_sub(1);
                    Outcome::Act(Action::None)
                }
                KeyCode::Right => {
                    *cursor = (*cursor + 1).min(value.chars());
                    Outcome::Act(Action::None)
                }
                KeyCode::Home => {
                    *cursor = 0;
                    Outcome::Act(Action::None)
                }
                KeyCode::End => {
                    *cursor = value.chars();
                    Outcome::Act(Action::None)
                }
                KeyCode::Backspace if *cursor > 0 => {
                    value.remove_before(*cursor);
                    *cursor -= 1;
                    Outcome::Act(Action::Edited)
                }
                KeyCode::Delete if *cursor < value.chars() => {
                    value.remove_before(*cursor + 1);
                    Outcome::Act(Action::Edited)
                }
                KeyCode::Char(ch) if !control => match value.insert(*cursor, ch) {
                    true => {
                        *cursor += 1;
                        Outcome::Act(Action::Edited)
                    }
                    false => Outcome::Act(Action::None),
                },
                _ => Outcome::Act(Action::None),
            },

            Field::Radio { options, index, .. } => match key.code {
                KeyCode::Left => {
                    *index = wrap(*index, -1, options.len());
                    Outcome::Act(Action::Edited)
                }
                KeyCode::Right | KeyCode::Char(' ') => {
                    *index = wrap(*index, 1, options.len());
                    Outcome::Act(Action::Edited)
                }
                KeyCode::Up => Outcome::Leave(-1),
                KeyCode::Down => Outcome::Leave(1),
                KeyCode::Enter => Outcome::Act(Action::Default),
                _ => Outcome::Act(Action::None),
            },

            Field::Checkbox { on, .. } => match key.code {
                KeyCode::Char(' ') => {
                    *on = !*on;
                    Outcome::Act(Action::Edited)
                }
                KeyCode::Up => Outcome::Leave(-1),
                KeyCode::Down => Outcome::Leave(1),
                KeyCode::Enter => Outcome::Act(Action::Default),
                _ => Outcome::Act(Action::None),
            },

            Field::Dropdown { .. } => match key.code {
                KeyCode::Enter | KeyCode::Char(' ') => Outcome::Act(Action::Open(id)),
                KeyCode::Up => Outcome::Leave(-1),
                KeyCode::Down => Outcome::Leave(1),
                _ => Outcome::Act(Action::None),
            },

            Field::List { rows, index, .. } => match scroll(key.code, index, rows.len()) {
                Some(true) => Outcome::Act(Action::Edited),
                Some(false) => Outcome::Act(Action::None),
                None => match key.code {
                    KeyCode::Up => Outcome::Leave(-1),
                    KeyCode::Down => Outcome::Leave(1),
                    KeyCode::Enter => Outcome::Act(Action::Default),
                    _ => Outcome::Act(Action::None),
                },
            },

            Field::Editor { rows, cursor, .. } => match scroll(key.code, cursor, *rows) {
                Some(_) => Outcome::Act(Action::None),
                None => match key.code {
                    KeyCode::Up => Outcome::Leave(-1),
                    KeyCode::Down => Outcome::Leave(1),
                    KeyCode::Enter | KeyCode::Char(' ') => Outcome::Act(Action::Activate(id)),
                    KeyCode::Delete => Outcome::Act(Action::Remove(id)),
                    _ => Outcome::Act(Action::None),
                },
            },
        };
        match outcome {
            Outcome::Act(action) => action,
            Outcome::Leave(delta) => self.moved(delta),
        }
    }
}

enum Outcome {
    Act(Action),
    Leave(isize),
}

fn scroll(code: KeyCode, index: &mut usize, len: usize) -> Option<bool> {
    let last = len.saturating_sub(1);
    let target = match code {
        KeyCode::Up if *index > 0 => *index - 1,
        KeyCode::Down if *index < last => *index + 1,
        KeyCode::PageUp => index.saturating_sub(PAGE),
        KeyCode::PageDown => (*index + PAGE).min(last),
        KeyCode::Home => 0,
        KeyCode::End => last,
        _ => return None,
    };
    let moved = target != *index;
    *index = target;
    Some(moved)
}
