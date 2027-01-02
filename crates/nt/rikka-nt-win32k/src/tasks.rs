use crate::activation;
use crate::create;
use crate::dragging;
use crate::events::{self, Notice, event, object};
use crate::geometry::Point;
use crate::input::Configured;
use crate::low_level::{self, Action};
use crate::messages::{WM_CANCELMODE, WM_SYSCOMMAND, call_window, post};
use crate::position;
use crate::session::Session;
use crate::writing;

const COMMAND_CLOSE: u64 = 0xf060;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Task {
    Configured(u32, Configured),
    Moved { window: u32, from: Point, by: Point },
    Close(u32),
    Dismissed(u32),
    Focused(u32),
    Unfocused(u32),
    Show(u32, u32),
    FollowCloak(u32),
    Destroy(u32),
    PlaceVisuals(u32),
    Compose,
    Drag,
    Render(u32),
    Event(Notice),
    Hooked(Action, bool),
}

impl Task {
    pub(crate) fn perform(self, session: &Session) {
        match self {
            Self::Configured(window, configured) => position::follow(session, window, configured),
            Self::Moved { window, from, by } => position::shift(session, window, from, by),
            Self::Close(window) => {
                post(session, window, WM_SYSCOMMAND, COMMAND_CLOSE, 0);
            }
            Self::Dismissed(window) => {
                let owner = session
                    .windows
                    .lock()
                    .get(window)
                    .map_or(0, |window| window.owner);
                for window in [window, owner] {
                    call_window(session, window, WM_CANCELMODE, 0, 0);
                }
            }
            Self::Focused(window) => {
                events::raise(session, event::FOREGROUND, window, object::WINDOW);
                activation::take_foreground(session, window);
            }
            Self::Unfocused(window) => {
                activation::deactivate(session, window);
                let desktop = session.root();
                events::raise(session, event::FOREGROUND, desktop, object::WINDOW);
            }
            Self::Show(window, how) => {
                position::show(session, window, how);
            }
            Self::FollowCloak(window) => position::follow_cloak(session, window),
            Self::Destroy(window) => {
                create::destroy(session, window);
            }
            Self::PlaceVisuals(window) => rikka_nt_graphics::window_changed(window.into()),
            Self::Compose => writing::deliver(),
            Self::Drag => dragging::deliver(),
            Self::Render(format) => session.clipboard.render(session, format),
            Self::Event(notice) => notice.deliver(),
            Self::Hooked(action, is_injected) => low_level::run(session, action, is_injected),
        }
    }
}
