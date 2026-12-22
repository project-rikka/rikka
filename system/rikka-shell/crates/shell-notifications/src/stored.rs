use rikka_notifications::Notification;
use rikka_open::Link;

use crate::look::Look;

#[derive(Debug)]
pub struct StoredNotification {
    pub notification: Notification,
    pub look: Look,
}

impl StoredNotification {
    #[must_use]
    pub(crate) fn new(notification: Notification, look: Look) -> StoredNotification {
        StoredNotification { notification, look }
    }

    #[must_use]
    pub fn id(&self) -> u32 {
        self.notification.id
    }
}

#[must_use]
pub(crate) fn link_at(notification: &Notification, at: usize) -> Option<Link> {
    let link = notification.body.links.get(at)?;
    Link::parse(&link.href).ok()
}
