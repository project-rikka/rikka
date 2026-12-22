use rikka_app::prelude::*;
use rikka_notify::{Invoked, Ledger, Notifications};

use crate::shell::Shell;
use browser_model::{DownloadKey, WindowId};

pub(crate) const ENTRY: &str = "rikka-browser";

#[derive(Debug, Default)]
pub(crate) struct Alerts {
    notifications: Notifications,
    shown: Ledger<DownloadNotice>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct DownloadNotice {
    pub(crate) item: DownloadKey,
    pub(crate) window: WindowId,
}

impl Alerts {
    pub(crate) fn notifications(&self) -> &Notifications {
        &self.notifications
    }
}

impl Shell {
    pub(crate) fn post(&mut self, desktop: rikka_notify::Notification, notice: DownloadNotice) {
        let notifications = {
            let page_services = self.browser().page_services();
            page_services.alerts_mut().notifications().clone()
        };
        spawn(
            async move { notifications.notify(&desktop).await },
            move |shell: &mut Shell, sent: rikka_notify::Result<rikka_notify::Id>| match sent {
                Ok(id) => {
                    let page_services = shell.browser().page_services();
                    page_services.alerts_mut().shown.record(id, notice);
                }
                Err(error) => tracing::warn!(%error, "failed to show notification"),
            },
        );
    }

    pub(crate) fn alert_event(&mut self, event: rikka_notify::Event) {
        let invoked = {
            let page_services = self.browser().page_services();
            page_services.alerts_mut().shown.settle(event)
        };
        if let Some(Invoked { shown, key, token }) = invoked {
            self.download_notice_answered(shown, &key, token);
        }
    }
}

pub(crate) fn activate(token: Option<String>) {
    if let Some(token) = token {
        request_window(WindowRequest::Activate(token));
    }
}
