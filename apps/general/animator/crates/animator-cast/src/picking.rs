use crate::prop::PropId;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SurfacePurpose {
    Screen(PropId),
    Lens(PropId),
    HangPoint(PropId),
    Lay(PropId),
}

impl SurfacePurpose {
    #[must_use]
    pub fn item(self) -> PropId {
        match self {
            Self::Screen(item) | Self::Lens(item) | Self::HangPoint(item) | Self::Lay(item) => item,
        }
    }
}
