use rikka_compositor_seat::{KeyFilter, KeySource, Keystroke, Modifiers as SeatModifiers};
use rikka_compositor_types::Press;
use rikka_input::{Chord, xkb};
use rikka_session::shortcuts::{Group, Shortcut};
use rikka_types::Modifiers;

use super::KeyAction;
use crate::context::person;
use crate::context::{WindowsCtx, switcher_ctx};
use crate::input::Input;
use crate::session::Claims;
use crate::windows::Windows;

pub(crate) fn modifiers(state: SeatModifiers) -> Modifiers {
    [
        (state.ctrl, Modifiers::CONTROL),
        (state.alt, Modifiers::ALT),
        (state.shift, Modifiers::SHIFT),
        (state.logo, Modifiers::LOGO),
    ]
    .into_iter()
    .filter(|(down, _)| *down)
    .fold(Modifiers::NONE, |all, (_, one)| all | one)
}

impl Input {
    pub(crate) fn bound(&self, keystroke: &Keystroke) -> Option<KeyAction> {
        let active = modifiers(keystroke.modifiers);
        let pressed = xkb::key(keystroke.sym);
        let bindings = self.bindings();
        bindings.resolve(active, pressed).or_else(|| {
            let printed = xkb::key(keystroke.latin?);
            (printed != pressed)
                .then(|| bindings.resolve(active, printed))
                .flatten()
        })
    }

    fn taken(&self, keystroke: &Keystroke, claims: &Claims, withheld: bool) -> Option<KeyAction> {
        self.bound(keystroke).filter(|action| match action {
            KeyAction::Run(shortcut) if shortcut.is_hardware() => claims.holds(*shortcut),
            _ => !withheld,
        })
    }
}

impl WindowsCtx<'_> {
    pub(crate) fn filter(&mut self, keystroke: &Keystroke) -> KeyFilter {
        match keystroke.press {
            Press::Pressed => self.stop_shortcut_repeat(),
            Press::Released => self.release_shortcut_key(keystroke.code),
        }
        if self.windows.desktop.locked() {
            switcher_ctx!(self).abandon_switch();
            return match keystroke.press {
                Press::Pressed => match self.input.taken(keystroke, &self.session.claims, true) {
                    Some(action) => self.run_bound(keystroke, action),
                    None => KeyFilter::Forward,
                },
                Press::Released => KeyFilter::Forward,
            };
        }
        if let Some(filtered) = self.switch_key(keystroke) {
            return filtered;
        }
        if keystroke.press != Press::Pressed {
            return KeyFilter::Forward;
        }
        let action = self.input.taken(
            keystroke,
            &self.session.claims,
            keystroke.shortcuts_inhibited,
        );
        match action {
            Some(KeyAction::Run(Shortcut::SwitchWindows)) => {
                return self.begin_switch_from(keystroke, false);
            }
            Some(KeyAction::Run(Shortcut::SwitchWindowsBack)) => {
                return self.begin_switch_from(keystroke, true);
            }
            _ if keystroke.seat == self.input.seat => person!(self).restore_keyboard(),
            _ => {}
        }
        if keystroke.shortcuts_inhibited && action.is_none() {
            return KeyFilter::Forward;
        }
        let pressed = xkb::key(keystroke.sym);
        if self.snap_escaped(pressed) {
            return KeyFilter::Consume;
        }
        let Some(action) = action else {
            return KeyFilter::Forward;
        };
        if let KeyAction::Run(shortcut) = action
            && !arranges(self.windows, shortcut.group())
        {
            return KeyFilter::Forward;
        }
        self.run_bound(keystroke, action)
    }

    fn run_bound(&mut self, keystroke: &Keystroke, action: KeyAction) -> KeyFilter {
        let active = modifiers(keystroke.modifiers);
        tracing::debug!(
            "{} runs {action:?}",
            Chord::new(active, xkb::key(keystroke.sym))
        );
        self.input.actions.push(action);
        if let KeyAction::Run(shortcut) = action
            && keystroke.seat == self.input.seat
            && matches!(keystroke.source, KeySource::Device(_))
        {
            self.repeat_shortcut(keystroke.code, shortcut);
        }
        self.frames.input_arrived();
        KeyFilter::Consume
    }
}

fn arranges(windows: &Windows, group: Group) -> bool {
    match group {
        Group::Tiling => windows.tiling_mode(),
        Group::Dwindle => windows.dwindle_mode(),
        Group::Columns => windows.scrolling_mode(),
        Group::Session | Group::Window | Group::Workspace | Group::Desktop | Group::Hardware => {
            true
        }
    }
}
