use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use installer_core::Step;

use crate::{
    app::{App, Outcome},
    dialog,
    form::{Action, ButtonId, Field, FieldId},
    overlay::{Confirm, Decision, Overlay},
};

const PAGE: isize = 10;

impl App {
    pub(crate) fn key(&mut self, key: KeyEvent) {
        if key.kind == KeyEventKind::Release {
            return;
        }

        if quits(&key) {
            self.ask_to_quit();
            return;
        }

        if self.is_reading() {
            return;
        }

        let typing = matches!(self.form().focused(), Some(Field::Text { .. }));
        let help = key.code == KeyCode::F(1) || (key.code == KeyCode::Char('?') && !typing);
        if help && self.overlay().is_none() {
            self.show(Overlay::Help);
            return;
        }

        if self.overlay().is_some() {
            self.key_overlay(key);
        } else if self.step() == Step::Install {
            self.key_install(key);
        } else if !(self.step() == Step::Summary && self.scroll_summary_by(key.code)) {
            let action = self.form_mut().key(key);
            self.act(action);
        }
    }

    fn act(&mut self, action: Action) {
        match action {
            Action::Edited => self.refresh(),
            Action::Default | Action::Press(ButtonId::Next | ButtonId::Install) => self.advance(),
            Action::Back | Action::Press(ButtonId::Back) => self.retreat(),
            Action::Open(id) => self.open_picker(id),
            Action::Activate(FieldId::Partitions) => self.open_editor_menu(),
            Action::Remove(FieldId::Partitions) => self.remove_at_cursor(),
            Action::Press(ButtonId::Quit) => self.quit(Outcome::Quit),
            Action::Press(ButtonId::Reboot) => self.quit(Outcome::Reboot),
            Action::None
            | Action::Cancel
            | Action::Activate(_)
            | Action::Remove(_)
            | Action::Press(ButtonId::Cancel | ButtonId::Apply) => {}
        }
    }

    fn ask_to_quit(&mut self) {
        if self.install().finished() {
            self.quit(Outcome::Quit);
            return;
        }
        let body = match self.step() {
            Step::Install => vec![
                "The install is still running.".to_owned(),
                "Leaving now leaves the disk half written.".to_owned(),
            ],
            _ => vec!["The answers are not kept.".to_owned()],
        };
        self.show(Overlay::Confirm(Confirm::new(
            "Quit the installer",
            body,
            Decision::Quit,
        )));
    }

    fn scroll_summary_by(&mut self, code: KeyCode) -> bool {
        let delta = match code {
            KeyCode::Up => -1,
            KeyCode::Down => 1,
            KeyCode::PageUp => -PAGE,
            KeyCode::PageDown => PAGE,
            KeyCode::Home => isize::MIN,
            KeyCode::End => isize::MAX,
            _ => return false,
        };
        self.scroll_summary(delta);
        true
    }

    fn key_overlay(&mut self, key: KeyEvent) {
        let Some(overlay) = self.overlay_mut() else {
            return;
        };
        match overlay {
            Overlay::Help | Overlay::Notice(_) => self.dismiss(),
            Overlay::Picker(picker) => match key.code {
                KeyCode::Enter => {
                    let (field, chosen) = (picker.field, picker.selected());
                    match chosen {
                        Some(chosen) => self.take_pick(field, chosen),
                        None => self.dismiss(),
                    }
                }
                KeyCode::Esc => self.dismiss(),
                KeyCode::Up => picker.move_by(-1),
                KeyCode::Down => picker.move_by(1),
                KeyCode::PageUp => picker.move_by(-PAGE),
                KeyCode::PageDown => picker.move_by(PAGE),
                KeyCode::Backspace => picker.pop(),
                KeyCode::Char(ch) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                    picker.push(ch);
                }
                _ => {}
            },
            Overlay::Confirm(confirm) => match key.code {
                KeyCode::Esc | KeyCode::Char('n' | 'N') => self.dismiss(),
                KeyCode::Enter => {
                    let decision = confirm.yes.then_some(confirm.action);
                    self.decide(decision);
                }
                KeyCode::Char('y' | 'Y') => {
                    let decision = Some(confirm.action);
                    self.decide(decision);
                }
                KeyCode::Left | KeyCode::Right | KeyCode::Tab | KeyCode::BackTab => {
                    confirm.yes = !confirm.yes;
                }
                _ => {}
            },
            Overlay::Menu(menu) => match key.code {
                KeyCode::Up => menu.move_by(-1),
                KeyCode::Down => menu.move_by(1),
                KeyCode::Enter | KeyCode::Char(' ') => match menu.chosen() {
                    Some(command) => self.run(command),
                    None => self.dismiss(),
                },
                KeyCode::Esc => self.dismiss(),
                _ => {}
            },
            Overlay::Partition(dialog) => match dialog.key(key) {
                dialog::Outcome::Stay => {}
                dialog::Outcome::Close => self.dismiss(),
                dialog::Outcome::Apply => self.apply_dialog(),
            },
        }
    }

    fn decide(&mut self, decision: Option<Decision>) {
        self.dismiss();
        match decision {
            Some(Decision::BeginInstall) => self.begin_install(),
            Some(Decision::Quit) => self.quit(Outcome::Quit),
            None => {}
        }
    }

    fn key_install(&mut self, key: KeyEvent) {
        let page = self.install().log().viewport() as isize;
        let log = self.install_mut().log_mut();
        match key.code {
            KeyCode::Up => log.scroll(-1),
            KeyCode::Down => log.scroll(1),
            KeyCode::PageUp => log.scroll(-page),
            KeyCode::PageDown => log.scroll(page),
            KeyCode::End => log.scroll(isize::MAX),
            _ => {
                let action = self.form_mut().key(key);
                self.act(action);
            }
        }
    }
}

fn quits(key: &KeyEvent) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL) && matches!(key.code, KeyCode::Char('q' | 'c'))
}
