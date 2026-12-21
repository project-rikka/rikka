use std::sync::Arc;

use jiff::Timestamp;

use crate::text::Rich;
use crate::tweet::Tweet;
use crate::user::User;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
    pub id: String,
    pub kind: NotificationKind,
    pub message: Rich,
    pub users: Vec<Arc<User>>,
    pub tweets: Vec<Arc<Tweet>>,
    pub at: Option<Timestamp>,
    pub url: Option<String>,
    pub unread: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NotificationKind {
    Like,
    Repost,
    Follow,
    Mention,
    Reply,
    Quote,
    Alert,
    Milestone,
    Security,
    Live,
    List,
    Community,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NotificationTab {
    All,
    Verified,
    Mentions,
}

impl NotificationKind {
    #[must_use]
    pub fn from_icon(icon: &str) -> NotificationKind {
        match icon {
            "heart_icon" => NotificationKind::Like,
            "retweet_icon" => NotificationKind::Repost,
            "person_icon" => NotificationKind::Follow,
            "reply_icon" => NotificationKind::Reply,
            "quote_icon" => NotificationKind::Quote,
            "bell_icon" | "recommendation_icon" | "topic_icon" => NotificationKind::Alert,
            "milestone_icon" | "bird_icon" | "birdwatch_icon" => NotificationKind::Milestone,
            "security_alert_icon" | "safety_icon" => NotificationKind::Security,
            "spaces_icon" | "live_icon" => NotificationKind::Live,
            "list_icon" => NotificationKind::List,
            "community_icon" => NotificationKind::Community,
            _ => NotificationKind::Other,
        }
    }
}

impl NotificationTab {
    pub const ALL: [NotificationTab; 3] = [
        NotificationTab::All,
        NotificationTab::Verified,
        NotificationTab::Mentions,
    ];

    #[must_use]
    pub fn timeline_type(self) -> &'static str {
        match self {
            NotificationTab::All => "All",
            NotificationTab::Verified => "Verified",
            NotificationTab::Mentions => "Mentions",
        }
    }
}
