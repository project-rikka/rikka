use rikka_types::Color;
use serde::{Deserialize, Deserializer};

use crate::derive;
use crate::overrides::{ColorKey, Overrides};
use crate::variant::Variant;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    Base,
    Surface,
    Overlay,
    Border,
    Text,
    Subtext,
    Muted,
    Cursor,
    Accent,
    Error,
    Warning,
    Success,
    Red,
    Orange,
    Yellow,
    Green,
    Cyan,
    Blue,
    Purple,
    Magenta,
}

impl Role {
    pub const COUNT: usize = 20;

    pub const REQUIRED: [Role; 2] = [Role::Base, Role::Accent];

    #[must_use]
    pub fn is_required(self) -> bool {
        Self::REQUIRED.contains(&self)
    }

    pub(crate) fn index(self) -> usize {
        self as usize
    }
}

impl ColorKey for Role {
    const ALL: &'static [Role] = &[
        Role::Base,
        Role::Surface,
        Role::Overlay,
        Role::Border,
        Role::Text,
        Role::Subtext,
        Role::Muted,
        Role::Cursor,
        Role::Accent,
        Role::Error,
        Role::Warning,
        Role::Success,
        Role::Red,
        Role::Orange,
        Role::Yellow,
        Role::Green,
        Role::Cyan,
        Role::Blue,
        Role::Purple,
        Role::Magenta,
    ];

    fn slug(self) -> &'static str {
        match self {
            Role::Base => "base",
            Role::Surface => "surface",
            Role::Overlay => "overlay",
            Role::Border => "border",
            Role::Text => "text",
            Role::Subtext => "subtext",
            Role::Muted => "muted",
            Role::Cursor => "cursor",
            Role::Accent => "accent",
            Role::Error => "error",
            Role::Warning => "warning",
            Role::Success => "success",
            Role::Red => "red",
            Role::Orange => "orange",
            Role::Yellow => "yellow",
            Role::Green => "green",
            Role::Cyan => "cyan",
            Role::Blue => "blue",
            Role::Purple => "purple",
            Role::Magenta => "magenta",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct ThemeColors {
    base: Color,
    accent: Color,
    declared: Overrides<Role>,
}

impl ThemeColors {
    pub fn new(base: Color, accent: Color) -> Self {
        Self {
            base,
            accent,
            declared: Overrides::new(),
        }
    }

    #[must_use]
    pub fn base(&self) -> Color {
        self.base
    }

    #[must_use]
    pub fn accent(&self) -> Color {
        self.accent
    }

    #[must_use]
    pub fn get(&self, role: Role) -> Option<Color> {
        match role {
            Role::Base => Some(self.base),
            Role::Accent => Some(self.accent),
            _ => self.declared.get(role),
        }
    }

    pub fn set(&mut self, role: Role, color: Color) {
        match role {
            Role::Base => self.base = color,
            Role::Accent => self.accent = color,
            _ => self.declared.set(role, color),
        }
    }

    pub fn with(mut self, role: Role, color: Color) -> Self {
        self.set(role, color);
        self
    }

    pub fn derive(&mut self, role: Role) -> bool {
        if role.is_required() {
            return false;
        }
        self.declared.clear(role);
        true
    }

    pub fn declared(&self) -> impl Iterator<Item = (Role, Color)> + '_ {
        Role::ALL
            .iter()
            .filter_map(|role| self.get(*role).map(|color| (*role, color)))
    }

    pub fn resolve(&self, variant: Variant) -> ResolvedColors {
        derive::resolve(self, variant)
    }
}

impl<'de> Deserialize<'de> for ThemeColors {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut declared = Overrides::<Role>::deserialize(deserializer)?;
        let mut required = |role: Role| {
            declared.take(role).ok_or_else(|| {
                serde::de::Error::custom(format_args!("missing color `{}`", role.slug()))
            })
        };
        let base = required(Role::Base)?;
        let accent = required(Role::Accent)?;
        Ok(Self {
            base,
            accent,
            declared,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResolvedColors {
    colors: [Color; Role::COUNT],
}

impl ResolvedColors {
    pub(crate) fn new(colors: [Color; Role::COUNT]) -> Self {
        Self { colors }
    }

    #[must_use]
    pub fn get(&self, role: Role) -> Color {
        self.colors[role.index()]
    }
}
