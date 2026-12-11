use crate::setting::PropSetting;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PropKind {
    Stage,
    Accessory,
    Camera,
}

impl PropKind {
    #[must_use]
    pub fn attaches(self) -> bool {
        matches!(self, Self::Accessory | Self::Camera)
    }

    #[must_use]
    pub fn is_drawn(self) -> bool {
        matches!(self, Self::Stage | Self::Accessory)
    }

    #[must_use]
    pub fn settings(self) -> &'static [PropSetting] {
        match self {
            Self::Stage | Self::Accessory => &PropSetting::MODEL,
            Self::Camera => &PropSetting::CAMERA,
        }
    }
}
