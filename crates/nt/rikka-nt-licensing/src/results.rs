use rikka_nt_com::HResult;

/// Why the store does not do what a program asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    InvalidLicense,
    NotStored,
    NoSuchValue,
    NotSupported,
    NotGranted,
    NotConsumed,
    ProductNotInstalled,
    KeyNotInstalled,
    OtherType,
    Unwritable,
}

impl From<Refusal> for HResult {
    fn from(refusal: Refusal) -> Self {
        Self(match refusal {
            Refusal::NotConsumed => 0xc004_f002,
            Refusal::NotStored => 0xc004_f011,
            Refusal::NoSuchValue => 0xc004_f012,
            Refusal::NotGranted => 0xc004_f013,
            Refusal::KeyNotInstalled => 0xc004_f014,
            Refusal::ProductNotInstalled => 0xc004_f015,
            Refusal::NotSupported => 0xc004_f016,
            Refusal::OtherType => 0xc004_f01e,
            Refusal::InvalidLicense => 0xc004_f01f,
            Refusal::Unwritable => return Self::ACCESS_DENIED,
        })
    }
}
