use std::sync::Arc;

use zbus::Connection;
use zbus::fdo::DBusProxy;
use zbus::message::Header;
use zbus::names::BusName;

use crate::inhibitions::Inhibitions;

pub(crate) struct Server {
    inhibitions: Arc<Inhibitions>,
}

impl Server {
    pub(crate) fn new(inhibitions: Arc<Inhibitions>) -> Server {
        Server { inhibitions }
    }
}

#[zbus::interface(name = "org.freedesktop.ScreenSaver")]
impl Server {
    async fn inhibit(
        &self,
        application_name: String,
        reason_for_inhibit: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> zbus::fdo::Result<u32> {
        let owner = header
            .sender()
            .ok_or_else(|| zbus::fdo::Error::Failed("an inhibition needs a sender".to_owned()))?
            .to_owned();
        let cookie = self
            .inhibitions
            .inhibit(owner.as_str(), application_name, reason_for_inhibit);
        let present = DBusProxy::new(connection)
            .await?
            .name_has_owner(BusName::from(owner.as_ref()))
            .await?;
        if !present {
            self.inhibitions.forget(owner.as_str());
        }
        Ok(cookie)
    }

    fn un_inhibit(&self, cookie: u32, #[zbus(header)] header: Header<'_>) {
        if let Some(owner) = header.sender() {
            self.inhibitions.release(owner.as_str(), cookie);
        }
    }
}

impl std::fmt::Debug for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Server").finish_non_exhaustive()
    }
}
