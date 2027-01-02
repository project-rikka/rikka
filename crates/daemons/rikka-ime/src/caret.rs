use rikka_seam::Version;
use rikka_types::Rect;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Caret {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Where the focused client takes text, as the compositor knows it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Typing {
    pub caret: Option<Caret>,
    /// How many pixels X11 clients count for one logical unit.
    pub x11_units: f64,
}

impl Default for Typing {
    fn default() -> Self {
        Self {
            caret: None,
            x11_units: 1.0,
        }
    }
}

impl Typing {
    /// The caret in logical units, or else the `spot` that fcitx heard from an X11 client.
    #[must_use]
    pub fn rect(&self, spot: Option<Rect>) -> Option<Rect> {
        let heard = || Some(spot?.scale((1.0 / self.x11_units) as f32));
        self.caret.map(|caret| caret.rect()).or_else(heard)
    }
}

impl Caret {
    pub const CAPABILITY: &'static str = "rikka.caret";
    pub const VERSION: Version = Version::new(2, 0);

    pub const WHERE: &'static str = "where";

    pub const MOVED: &'static str = "moved";

    pub const AIM: &'static str = "aim";

    #[must_use]
    pub fn rect(&self) -> Rect {
        Rect::new(
            self.x as f32,
            self.y as f32,
            self.width as f32,
            self.height as f32,
        )
    }
}
