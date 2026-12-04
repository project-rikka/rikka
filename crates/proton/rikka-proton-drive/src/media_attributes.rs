use jiff::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MediaAttributes {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    duration: Option<f64>,
}

impl MediaAttributes {
    #[must_use]
    pub fn new() -> MediaAttributes {
        MediaAttributes::default()
    }

    #[must_use]
    pub fn with_size(mut self, width: u32, height: u32) -> MediaAttributes {
        self.width = Some(width);
        self.height = Some(height);
        self
    }

    #[must_use]
    pub fn width(&self) -> Option<u32> {
        self.width
    }

    #[must_use]
    pub fn height(&self) -> Option<u32> {
        self.height
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Location {
    pub latitude: f64,
    pub longitude: f64,
}

impl Location {
    #[must_use]
    pub fn new(latitude: f64, longitude: f64) -> Location {
        Location {
            latitude,
            longitude,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CameraAttributes {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capture_time: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orientation: Option<u8>,
}

impl CameraAttributes {
    #[must_use]
    pub fn new() -> CameraAttributes {
        CameraAttributes::default()
    }

    #[must_use]
    pub fn captured_at(&self) -> Option<Timestamp> {
        self.capture_time
            .as_deref()
            .and_then(|value| value.parse().ok())
    }
}
