use rikka_wayland_client::xdg_toplevel::{State, WmCapabilities};
use rikka_wayland_client::zxdg_toplevel_decoration_v1::Mode;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct States {
    pub(crate) maximized: bool,
    pub(crate) fullscreen: bool,
    pub(crate) resizing: bool,
    pub(crate) tiled: Tiled,
}

impl States {
    pub(crate) fn is_floating(self) -> bool {
        !self.maximized && !self.fullscreen
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Tiled {
    pub(crate) left: bool,
    pub(crate) right: bool,
    pub(crate) top: bool,
    pub(crate) bottom: bool,
}

impl Tiled {
    pub(crate) fn is_whole(self) -> bool {
        self.left && self.right && self.top && self.bottom
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Offers {
    pub(crate) minimize: bool,
    pub(crate) maximize: bool,
}

impl Default for Offers {
    fn default() -> Offers {
        Offers {
            minimize: true,
            maximize: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Configured {
    pub(crate) serial: u32,
    pub(crate) size: Option<(u32, u32)>,
    pub(crate) states: States,
    pub(crate) bounds: Option<(u32, u32)>,
    pub(crate) server_side: Option<bool>,
    pub(crate) offers: Offers,
}

#[derive(Debug, Default)]
pub(crate) struct Configuring {
    size: Option<(u32, u32)>,
    states: States,
    bounds: Option<(u32, u32)>,
    server_side: Option<bool>,
    offers: Offers,
}

impl Configuring {
    pub(crate) fn restart(&mut self) {
        *self = Configuring {
            offers: self.offers,
            ..Configuring::default()
        };
    }

    pub(crate) fn toplevel(&mut self, width: i32, height: i32, states: &[u8]) {
        self.size = match (u32::try_from(width), u32::try_from(height)) {
            (Ok(width), Ok(height)) if width > 0 && height > 0 => Some((width, height)),
            _ => None,
        };
        self.states = States::default();
        for raw in states.as_chunks::<4>().0 {
            let raw = u32::from_ne_bytes(*raw);
            match State::try_from(raw) {
                Ok(State::Maximized) => self.states.maximized = true,
                Ok(State::Fullscreen) => self.states.fullscreen = true,
                Ok(State::Resizing) => self.states.resizing = true,
                Ok(State::TiledLeft) => self.states.tiled.left = true,
                Ok(State::TiledRight) => self.states.tiled.right = true,
                Ok(State::TiledTop) => self.states.tiled.top = true,
                Ok(State::TiledBottom) => self.states.tiled.bottom = true,
                _ => {}
            }
        }
    }

    pub(crate) fn bounded(&mut self, width: i32, height: i32) {
        self.bounds = match (u32::try_from(width), u32::try_from(height)) {
            (Ok(width), Ok(height)) if width > 0 && height > 0 => Some((width, height)),
            _ => None,
        };
    }

    pub(crate) fn capable(&mut self, capabilities: &[u8]) {
        self.offers = Offers {
            minimize: false,
            maximize: false,
        };
        for raw in capabilities.as_chunks::<4>().0 {
            match WmCapabilities::try_from(u32::from_ne_bytes(*raw)) {
                Ok(WmCapabilities::Minimize) => self.offers.minimize = true,
                Ok(WmCapabilities::Maximize) => self.offers.maximize = true,
                _ => {}
            }
        }
    }

    pub(crate) fn decorated(&mut self, mode: Result<Mode, rikka_wayland_client::UnknownValue>) {
        self.server_side = match mode {
            Ok(Mode::ServerSide) => Some(true),
            Ok(Mode::ClientSide) => Some(false),
            _ => self.server_side,
        };
    }

    pub(crate) fn done(&self, serial: u32) -> Configured {
        Configured {
            serial,
            size: self.size,
            states: self.states,
            bounds: self.bounds,
            server_side: self.server_side,
            offers: self.offers,
        }
    }
}
