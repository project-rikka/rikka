use jiff::Timestamp;
use rikka_proton_api::wire_enum;
use serde::{Deserialize, Serialize};

use crate::identifier::NotificationId;

wire_enum! {
    pub enum NotificationState: default Unread {
        Unread = 0,
        Read = 1,
        Dismissed = 2,
    }
}

wire_enum! {
    pub enum NotificationDisplay: default Banner {
        Banner = 0,
        Modal = 1,
        Promo = 2,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationCta {
    #[serde(rename = "Text", default)]
    pub text: String,
    #[serde(rename = "Type", default)]
    pub kind: String,
    #[serde(rename = "Ref", default)]
    pub reference: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct NotificationTheme {
    #[serde(default)]
    pub background_image_url: String,
    #[serde(default)]
    pub content_image_url: String,
    #[serde(rename = "ClosePromoTextColor", default)]
    pub close_text_color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationPromo {
    #[serde(rename = "StartMinimized", default)]
    pub start_minimized: bool,
    #[serde(rename = "ClosePromoText", default)]
    pub close_text: String,
    #[serde(rename = "MinimizedPromoText", default)]
    pub minimized_text: String,
    #[serde(rename = "LightThemeContents")]
    pub light: NotificationTheme,
    #[serde(rename = "DarkThemeContents")]
    pub dark: NotificationTheme,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct NotificationContent {
    #[serde(default)]
    pub image_url: Option<String>,
    #[serde(rename = "DisplayType", default)]
    pub display: NotificationDisplay,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default)]
    pub cta: Option<NotificationCta>,
    #[serde(rename = "PromoContents", default)]
    pub promo: Option<NotificationPromo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Notification {
    #[serde(rename = "ID")]
    pub id: NotificationId,
    #[serde(rename = "NotificationKey", default)]
    pub key: String,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub start_time: Timestamp,
    #[serde(default, with = "rikka_proton_api::unix_seconds::optional")]
    pub end_time: Option<Timestamp>,
    #[serde(default)]
    pub state: NotificationState,
    #[serde(default)]
    pub priority: i64,
    pub content: NotificationContent,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct NotificationPage {
    #[serde(rename = "Notifications", default)]
    pub(crate) notifications: Vec<Notification>,
    #[serde(rename = "LastID", default)]
    pub(crate) last_id: Option<String>,
}
