use rikka_proton_api::{Page, Paging};

use crate::api::{Notification, NotificationPage};
use crate::client::{PREFIX, PassClient};
use crate::error::Result;

impl PassClient {
    pub async fn notifications(&self) -> Result<Vec<Notification>> {
        Ok(self
            .api()
            .get(format!("{PREFIX}/notification"))
            .pages(Paging::since())
            .field("Notifications")
            .collect(|page: NotificationPage| Page::new(page.notifications).next(page.last_id))
            .await?)
    }
}
