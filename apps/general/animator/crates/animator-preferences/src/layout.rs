use rikka_settings::{Key, Role, Schema};

use super::Preferences;

const LAYOUT: &str = "layout";
const STUDIO: &str = "studio";
const MMD: &str = "mmd";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Layout {
    #[default]
    Studio,
    Mmd,
}

impl Layout {
    fn name(self) -> &'static str {
        match self {
            Self::Studio => STUDIO,
            Self::Mmd => MMD,
        }
    }

    fn named(name: &str) -> Option<Self> {
        match name {
            STUDIO => Some(Self::Studio),
            MMD => Some(Self::Mmd),
            _ => None,
        }
    }
}

impl Preferences {
    pub fn layout(&self) -> Layout {
        Layout::named(&self.0.borrow().get::<String>(LAYOUT)).unwrap_or_default()
    }

    pub fn keep_layout(&self, layout: Layout) {
        self.0.borrow_mut().set(LAYOUT, layout.name());
    }
}

pub(super) fn keys(schema: Schema) -> Schema {
    schema.key(
        Key::string(LAYOUT, STUDIO)
            .choices([STUDIO.to_owned(), MMD.to_owned()])
            .summary("Window layout: Animator's own studio or the MikuMikuDance-compatible one")
            .role(Role::State),
    )
}
