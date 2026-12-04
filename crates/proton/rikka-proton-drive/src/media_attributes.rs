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
    latitude: f64,
    longitude: f64,
}

impl Location {
    #[must_use]
    pub fn new(latitude: f64, longitude: f64) -> Location {
        Location {
            latitude,
            longitude,
        }
    }

    #[must_use]
    pub fn latitude(&self) -> f64 {
        self.latitude
    }

    #[must_use]
    pub fn longitude(&self) -> f64 {
        self.longitude
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CameraAttributes {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    capture_time: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    device: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    orientation: Option<u8>,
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

    #[must_use]
    pub fn device(&self) -> Option<&str> {
        self.device.as_deref()
    }

    #[must_use]
    pub fn orientation(&self) -> Option<u8> {
        self.orientation
    }
}
