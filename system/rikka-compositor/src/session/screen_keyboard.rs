use rikka_seam::{Call, EventInfo, Manifest, Method, MethodInfo, Publisher, Service};
use rikka_session::screen_keyboard::{CAPABILITY, CHANGED, VERSION, WANTED};

use super::announced::Announced;
use crate::state::Compositor;

#[derive(Debug)]
pub(crate) struct ScreenKeyboard {
    tablet_mode: bool,
    text_entry: bool,
    allowed: bool,
    wanted: Announced<bool>,
}

impl Default for ScreenKeyboard {
    fn default() -> Self {
        Self {
            tablet_mode: false,
            text_entry: false,
            allowed: false,
            wanted: Announced::new(CHANGED),
        }
    }
}

impl ScreenKeyboard {
    pub(crate) fn attach(&mut self, publisher: Publisher) {
        self.wanted.attach(publisher);
    }

    pub(crate) fn set_tablet_mode(&mut self, on: bool) {
        self.tablet_mode = on;
        self.settle();
    }

    pub(crate) fn set_text_entry(&mut self, active: bool) {
        self.text_entry = active;
        self.settle();
    }

    pub(crate) fn allow(&mut self, allowed: bool) {
        self.allowed = allowed;
        self.settle();
    }

    fn settle(&mut self) {
        self.wanted
            .publish(self.allowed && self.tablet_mode && self.text_entry);
    }
}

#[derive(Debug)]
pub(crate) struct ScreenKeyboardService;

impl Service<Compositor> for ScreenKeyboardService {
    fn manifest(&self) -> Manifest {
        Manifest::new(CAPABILITY, VERSION)
            .summary("When the on-screen keyboard is wanted")
            .method(MethodInfo::new(WANTED).summary(
                "Whether a text field waits for typing while the machine is in tablet mode",
            ))
            .event(
                EventInfo::new(CHANGED)
                    .summary("The on-screen keyboard became wanted or unwanted")
                    .latest(),
            )
    }

    fn call(&mut self, compositor: &mut Compositor, method: Method, call: Call) {
        match &*method {
            WANTED => compositor.session.screen_keyboard.wanted.answer(call),
            _ => call.unknown_method(),
        }
    }
}

impl Compositor {
    pub(crate) fn follow_screen_keyboard(&mut self) {
        let allowed = self
            .settings
            .as_ref()
            .is_some_and(|settings| settings.screen_keyboard_in_tablet_mode());
        self.session.screen_keyboard.allow(allowed);
    }
}
