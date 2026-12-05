#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct KernelVersion {
    major: u32,
    minor: u32,
}

impl KernelVersion {
    pub(crate) const NTSYNC: Self = Self {
        major: 6,
        minor: 14,
    };

    pub(crate) fn from_release(release: &str) -> Option<Self> {
        let numeric = release
            .split(|ch: char| !ch.is_ascii_digit() && ch != '.')
            .next()?;
        let mut parts = numeric.split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next()?.parse().ok()?;
        Some(Self { major, minor })
    }
}
