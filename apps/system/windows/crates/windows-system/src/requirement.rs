#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    Required,
    Recommended,
    Optional,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Requirement {
    UserNamespaces,
    VulkanDrivers,
    Graphics32,
    Kernel,
    Ntsync,
    Gamescope,
    GamescopeNice,
}

impl Requirement {
    pub const ALL: [Self; 7] = [
        Self::UserNamespaces,
        Self::VulkanDrivers,
        Self::Graphics32,
        Self::Kernel,
        Self::Ntsync,
        Self::Gamescope,
        Self::GamescopeNice,
    ];

    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::UserNamespaces => "user-namespaces",
            Self::VulkanDrivers => "vulkan-drivers",
            Self::Graphics32 => "graphics-32bit",
            Self::Kernel => "kernel",
            Self::Ntsync => "ntsync",
            Self::Gamescope => "gamescope",
            Self::GamescopeNice => "gamescope-nice",
        }
    }

    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|requirement| requirement.id() == id)
    }

    #[must_use]
    pub fn severity(self) -> Severity {
        match self {
            Self::UserNamespaces | Self::VulkanDrivers => Severity::Required,
            Self::Graphics32 | Self::Kernel | Self::Ntsync => Severity::Recommended,
            Self::Gamescope | Self::GamescopeNice => Severity::Optional,
        }
    }
}
