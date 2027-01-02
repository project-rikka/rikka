/// How far the signature of a file is trusted, the least first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SigningLevel {
    Authenticode,
    Store,
    Microsoft,
    Windows,
    WindowsCore,
}

impl SigningLevel {
    const ALL: [Self; 5] = [
        Self::Authenticode,
        Self::Store,
        Self::Microsoft,
        Self::Windows,
        Self::WindowsCore,
    ];

    /// The number Windows has for it.
    #[must_use]
    pub fn number(self) -> u8 {
        match self {
            Self::Authenticode => 4,
            Self::Store => 6,
            Self::Microsoft => 8,
            Self::Windows => 12,
            Self::WindowsCore => 14,
        }
    }

    #[must_use]
    pub fn from_number(number: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|level| level.number() == number)
    }
}

/// Who signed a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signer {
    pub name: String,
    pub level: SigningLevel,
}
