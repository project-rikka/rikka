#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Wayland,
    X11,
    Seam,
    Bus,
}

impl Role {
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Role::Wayland => "wayland",
            Role::X11 => "x11",
            Role::Seam => "seam",
            Role::Bus => "bus",
        }
    }

    pub(crate) fn from_name(name: &str) -> Option<Role> {
        match name {
            "wayland" => Some(Role::Wayland),
            "x11" => Some(Role::X11),
            "seam" => Some(Role::Seam),
            "bus" => Some(Role::Bus),
            _ => None,
        }
    }
}
