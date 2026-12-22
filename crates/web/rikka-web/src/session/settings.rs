use rikka_types::Size;

const FIRST_KEY: u32 = 2;
const UNSHOWN: Size = Size::new(1280.0, 720.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WindowKey(u32);

impl WindowKey {
    pub const DEFAULT: WindowKey = WindowKey(1);

    #[must_use]
    pub const fn new(number: u32) -> WindowKey {
        WindowKey(number.saturating_add(FIRST_KEY))
    }

    #[must_use]
    pub fn number(self) -> Option<u32> {
        self.0.checked_sub(FIRST_KEY)
    }

    pub(crate) fn from_wire(key: u32) -> Option<WindowKey> {
        (key != 0).then_some(WindowKey(key))
    }

    pub(crate) fn wire(self) -> u32 {
        self.0
    }
}

#[must_use]
#[derive(Clone, Debug, PartialEq)]
pub struct SessionSettings {
    pub(crate) private: bool,
    pub(crate) user_agent: Option<String>,
    pub(crate) handle_load_requests: bool,
    pub(crate) size: Size,
    pub(crate) window: WindowKey,
    pub(crate) index: Option<u32>,
    pub(crate) background: bool,
}

impl Default for SessionSettings {
    fn default() -> SessionSettings {
        SessionSettings {
            private: false,
            user_agent: None,
            handle_load_requests: false,
            size: UNSHOWN,
            window: WindowKey::DEFAULT,
            index: None,
            background: false,
        }
    }
}

impl SessionSettings {
    pub fn new() -> SessionSettings {
        SessionSettings::default()
    }

    pub fn private(mut self, private: bool) -> SessionSettings {
        self.private = private;
        self
    }

    pub fn user_agent(mut self, agent: impl Into<String>) -> SessionSettings {
        self.user_agent = Some(agent.into());
        self
    }

    pub fn handle_load_requests(mut self, handle: bool) -> SessionSettings {
        self.handle_load_requests = handle;
        self
    }

    pub fn size(mut self, width: u32, height: u32) -> SessionSettings {
        self.size = Size::new(width.max(1) as f32, height.max(1) as f32);
        self
    }

    pub fn window(mut self, window: WindowKey) -> SessionSettings {
        self.window = window;
        self
    }

    pub fn index(mut self, index: u32) -> SessionSettings {
        self.index = Some(index);
        self
    }

    pub fn background(mut self, background: bool) -> SessionSettings {
        self.background = background;
        self
    }
}
