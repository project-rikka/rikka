use std::hash::{Hash, Hasher};
use std::sync::Arc;

use futures_channel::mpsc::UnboundedReceiver;
use rikka_engine_protocol::messages::command_tab::Command;
use rikka_engine_protocol::messages::{
    ActivateTab, CommandTab, ConfigureTab, Find as WireFind, GoToEntry, MoveTab, SaveTab, SetZoom,
    StartDownload, to_engine,
};

use crate::display::View;
use crate::runtime::Runtime;
use crate::runtime::gate::Gate;
use crate::session::content::UserContent;
use crate::session::core::{SessionCore, TabId};
use crate::session::event::Event;
use crate::session::find::Find;
use crate::session::load::Load;
use crate::session::page::PageState;
use crate::session::saved::SavedState;
use crate::session::settings::{SessionSettings, WindowKey};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EditCommand {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    PastePlain,
    Delete,
    SelectAll,
}

#[derive(Clone, Debug)]
pub struct Session {
    core: Arc<SessionCore>,
    runtime: Runtime,
}

impl PartialEq for Session {
    fn eq(&self, other: &Session) -> bool {
        Arc::ptr_eq(&self.core, &other.core)
    }
}

impl Eq for Session {}

impl Hash for Session {
    fn hash<H: Hasher>(&self, state: &mut H) {
        Arc::as_ptr(&self.core).hash(state);
    }
}

impl Session {
    pub(crate) fn new(core: Arc<SessionCore>, runtime: Runtime) -> Session {
        Session { core, runtime }
    }

    pub(crate) fn view(&self) -> &View {
        &self.core.view
    }

    #[must_use]
    pub fn runtime(&self) -> &Runtime {
        &self.runtime
    }

    #[must_use]
    pub fn events(&self) -> Option<UnboundedReceiver<Event>> {
        self.core.outbox.open()
    }

    #[must_use]
    pub fn page(&self) -> PageState {
        self.core.page()
    }

    #[must_use]
    pub fn settings(&self) -> &SessionSettings {
        &self.core.settings
    }

    #[must_use]
    pub fn is_open(&self) -> bool {
        !self.core.has_ended()
    }

    pub fn load(&self, load: impl Into<Load>) {
        let load = load.into();
        self.core
            .order(move |tab| to_engine::Message::Navigate(load.wire(tab)));
    }

    pub fn restore(&self, saved: &SavedState) {
        self.core.restore(saved.clone());
    }

    #[must_use]
    pub fn state(&self) -> SavedState {
        self.core.saved()
    }

    pub fn save(&self) {
        self.core
            .order(|tab| to_engine::Message::SaveTab(SaveTab { tab }));
    }

    pub fn reload(&self) {
        self.command(Command::Reload);
    }

    pub fn reload_bypassing_cache(&self) {
        self.command(Command::ReloadBypassingCache);
    }

    pub fn stop(&self) {
        self.command(Command::Stop);
    }

    pub fn go_back(&self) {
        self.command(Command::Back);
    }

    pub fn go_forward(&self) {
        self.command(Command::Forward);
    }

    pub fn go_to(&self, index: usize) {
        let index = u32::try_from(index).unwrap_or(u32::MAX);
        self.core
            .order(move |tab| to_engine::Message::GoToEntry(GoToEntry { tab, index }));
    }

    pub fn clear_history(&self) {
        self.command(Command::ClearHistory);
    }

    pub fn activate(&self) {
        self.core
            .order(|tab| to_engine::Message::ActivateTab(ActivateTab { tab }));
    }

    pub fn move_to(&self, window: WindowKey, index: u32) {
        self.core.order(move |tab| {
            to_engine::Message::MoveTab(MoveTab {
                tab,
                window_key: window.wire(),
                index,
            })
        });
    }

    pub fn set_visible(&self, visible: bool) {
        self.core.view.set_visible(visible);
    }

    pub fn set_zoom(&self, zoom: f64) {
        self.core
            .order(move |tab| to_engine::Message::SetZoom(SetZoom { tab, factor: zoom }));
    }

    pub fn set_muted(&self, muted: bool) {
        self.command(if muted {
            Command::Mute
        } else {
            Command::Unmute
        });
    }

    pub fn set_playing(&self, playing: bool) {
        self.command(if playing {
            Command::Play
        } else {
            Command::Pause
        });
    }

    pub fn stop_capture(&self) {
        self.command(Command::StopCapture);
    }

    pub fn open_blocked_popups(&self) {
        self.command(Command::OpenBlockedPopups);
    }

    pub fn exit_fullscreen(&self) {
        self.command(Command::ExitFullscreen);
    }

    pub fn toggle_devtools(&self) {
        self.command(Command::ToggleDevtools);
    }

    pub fn show_console(&self) {
        self.command(Command::ShowConsole);
    }

    pub fn pick_element(&self) {
        self.command(Command::PickElement);
    }

    pub fn handle_load_requests(&self, handle: bool) {
        self.core.order(move |tab| {
            to_engine::Message::ConfigureTab(ConfigureTab {
                tab,
                asks_navigation: handle,
            })
        });
    }

    pub fn edit(&self, edit: EditCommand) {
        self.command(match edit {
            EditCommand::Undo => Command::Undo,
            EditCommand::Redo => Command::Redo,
            EditCommand::Cut => Command::Cut,
            EditCommand::Copy => Command::Copy,
            EditCommand::Paste => Command::Paste,
            EditCommand::PastePlain => Command::PastePlain,
            EditCommand::Delete => Command::Delete,
            EditCommand::SelectAll => Command::SelectAll,
        });
    }

    pub fn find(&self, find: Find) {
        self.core
            .order(move |tab| to_engine::Message::Find(find.wire(tab)));
    }

    pub fn end_find(&self) {
        self.core.order(|tab| {
            to_engine::Message::Find(WireFind {
                tab,
                ..WireFind::default()
            })
        });
    }

    pub fn download(&self, uri: impl Into<String>) {
        let url = uri.into();
        self.core
            .order(move |tab| to_engine::Message::StartDownload(StartDownload { tab, url }));
    }

    pub fn user_content(&self) -> UserContent {
        self.core.content()
    }

    pub fn set_user_content(&self, content: UserContent) {
        self.core.set_content(content);
    }

    pub fn close(&self) {
        self.core.close();
    }

    pub(crate) fn order(&self, order: impl FnOnce(TabId) -> to_engine::Message + Send + 'static) {
        self.core.order(order);
    }

    pub(crate) fn order_with(&self, order: impl FnOnce(&Gate, TabId, &str) + Send + 'static) {
        self.core.order_with(order);
    }

    fn command(&self, command: Command) {
        self.core.order(move |tab| {
            to_engine::Message::CommandTab(CommandTab {
                tab,
                command: command.into(),
            })
        });
    }
}
