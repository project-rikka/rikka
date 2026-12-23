use std::sync::Arc;

use rikka_engine_protocol::messages::{
    TabHistory, TabIcons, TabSecurity, TabState, tab_icons, tab_security, tab_state,
};

#[derive(Clone, Debug, PartialEq)]
pub struct PageState {
    pub uri: String,
    pub title: String,
    pub loading: bool,
    pub progress: f64,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub crashed: bool,
    pub fullscreen: bool,
    pub zoom: f64,
    pub hovered_link: Option<String>,
    pub icons: Arc<[Icon]>,
    pub audible: bool,
    pub muted: bool,
    pub playback: Playback,
    pub capture: Capture,
    pub blocked: u32,
    pub blocked_popups: u32,
    pub security: Arc<Security>,
    pub history: Arc<[HistoryEntry]>,
    pub history_index: Option<usize>,
}

impl Default for PageState {
    fn default() -> PageState {
        PageState {
            uri: String::new(),
            title: String::new(),
            loading: false,
            progress: 0.0,
            can_go_back: false,
            can_go_forward: false,
            crashed: false,
            fullscreen: false,
            zoom: 1.0,
            hovered_link: None,
            icons: Arc::default(),
            audible: false,
            muted: false,
            playback: Playback::None,
            capture: Capture::default(),
            blocked: 0,
            blocked_popups: 0,
            security: Arc::default(),
            history: Arc::default(),
            history_index: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Icon {
    pub url: String,
    pub touch: bool,
    pub sizes: Vec<u32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Playback {
    #[default]
    None,
    Paused,
    Playing,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Capture {
    pub camera: bool,
    pub microphone: bool,
    pub screen: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SecurityLevel {
    #[default]
    None,
    Secure,
    Warning,
    Dangerous,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Security {
    pub level: SecurityLevel,
    pub certificate: Option<Vec<u8>>,
    pub certificate_overridden: bool,
    pub mixed_display: bool,
    pub mixed_active: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HistoryEntry {
    pub uri: String,
    pub title: String,
}

impl PageState {
    pub(crate) fn follow_state(&mut self, state: TabState) {
        self.playback = match state.playback() {
            tab_state::Playback::None => Playback::None,
            tab_state::Playback::Paused => Playback::Paused,
            tab_state::Playback::Playing => Playback::Playing,
        };
        self.uri = state.url;
        self.title = state.title;
        self.loading = state.loading;
        self.progress = state.progress;
        self.can_go_back = state.can_go_back;
        self.can_go_forward = state.can_go_forward;
        self.crashed = state.crashed;
        self.fullscreen = state.fullscreen;
        self.zoom = state.zoom;
        self.hovered_link = (!state.hovered_link.is_empty()).then_some(state.hovered_link);
        self.audible = state.audible;
        self.muted = state.muted;
        self.blocked = state.blocked;
        self.blocked_popups = state.blocked_popups;
        self.capture = Capture {
            camera: state.captures_camera,
            microphone: state.captures_microphone,
            screen: state.captures_screen,
        };
    }

    pub(crate) fn follow_icons(&mut self, icons: TabIcons) {
        self.icons = icons
            .icons
            .into_iter()
            .map(|icon| Icon {
                touch: icon.kind() == tab_icons::icon::Kind::Touch,
                url: icon.url,
                sizes: icon.sizes,
            })
            .collect();
    }

    pub(crate) fn follow_security(&mut self, security: TabSecurity) {
        self.security = Arc::new(Security {
            level: match security.level() {
                tab_security::Level::None => SecurityLevel::None,
                tab_security::Level::Secure => SecurityLevel::Secure,
                tab_security::Level::Warning => SecurityLevel::Warning,
                tab_security::Level::Dangerous => SecurityLevel::Dangerous,
            },
            certificate: (!security.certificate.is_empty()).then_some(security.certificate),
            certificate_overridden: security.certificate_overridden,
            mixed_display: security.mixed_display,
            mixed_active: security.mixed_active,
        });
    }

    pub(crate) fn follow_history(&mut self, history: TabHistory) {
        self.history_index = (!history.entries.is_empty()).then_some(history.index as usize);
        self.history = history
            .entries
            .into_iter()
            .map(|entry| HistoryEntry {
                uri: entry.url,
                title: entry.title,
            })
            .collect();
    }
}
