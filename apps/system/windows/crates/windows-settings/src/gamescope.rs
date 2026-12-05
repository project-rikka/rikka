use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

const MAX_EDGE: u32 = 16384;

const MAX_FRAME_LIMIT: u32 = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "(u32, u32)", into = "(u32, u32)")]
pub struct Resolution {
    width: u32,
    height: u32,
}

impl Resolution {
    pub fn new(width: u32, height: u32) -> Result<Resolution> {
        if width == 0 || height == 0 || width > MAX_EDGE || height > MAX_EDGE {
            return Err(Error::Resolution { width, height });
        }
        Ok(Resolution { width, height })
    }

    pub fn width(self) -> u32 {
        self.width
    }

    pub fn height(self) -> u32 {
        self.height
    }
}

impl TryFrom<(u32, u32)> for Resolution {
    type Error = Error;

    fn try_from((width, height): (u32, u32)) -> Result<Resolution> {
        Resolution::new(width, height)
    }
}

impl From<Resolution> for (u32, u32) {
    fn from(resolution: Resolution) -> (u32, u32) {
        (resolution.width, resolution.height)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ScaleFilter {
    #[default]
    Linear,
    Nearest,
    Fsr,
    Nis,
    Pixel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct Sharpness(u8);

impl Sharpness {
    pub const SHARPEST: Sharpness = Sharpness(0);

    pub const SOFTEST: Sharpness = Sharpness(20);

    pub fn new(value: u8) -> Result<Sharpness> {
        if value > Sharpness::SOFTEST.0 {
            return Err(Error::Sharpness(value));
        }
        Ok(Sharpness(value))
    }

    pub fn value(self) -> u8 {
        self.0
    }
}

impl Default for Sharpness {
    fn default() -> Sharpness {
        Sharpness(2)
    }
}

impl TryFrom<u8> for Sharpness {
    type Error = Error;

    fn try_from(value: u8) -> Result<Sharpness> {
        Sharpness::new(value)
    }
}

impl From<Sharpness> for u8 {
    fn from(sharpness: Sharpness) -> u8 {
        sharpness.0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WindowMode {
    Windowed,
    Borderless,
    #[default]
    Fullscreen,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gamescope {
    pub output: Option<Resolution>,
    pub render: Option<Resolution>,
    pub filter: ScaleFilter,
    pub sharpness: Sharpness,
    pub frame_limit: Option<u32>,
    pub mode: WindowMode,
    pub adaptive_sync: bool,
}

impl Gamescope {
    pub fn validate(&self) -> Result<()> {
        match self.frame_limit {
            Some(limit) if limit == 0 || limit > MAX_FRAME_LIMIT => Err(Error::FrameLimit(limit)),
            _ => Ok(()),
        }
    }
}
