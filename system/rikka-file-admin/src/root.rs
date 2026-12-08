use std::time::Duration;

use rikka_file_admin_protocol::{ACTION, Refusal};
use zbus::fdo::DBusProxy;
use zbus::message::Header;
use zbus::names::{BusName, OwnedUniqueName};
use zbus::object_server::ObjectServer;
use zbus::zvariant::OwnedObjectPath;
use zbus::{Connection, interface};

use crate::session::Session;
use crate::sessions::Sessions;

const AUTHORIZATION_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Debug)]
pub(crate) struct Root {
    sessions: Sessions,
}

impl Root {
    pub(crate) fn new(sessions: Sessions) -> Self {
        Self { sessions }
    }
}

#[interface(name = "os.rikka.FileAdmin1")]
impl Root {
    async fn open(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> Result<OwnedObjectPath, Refusal> {
        let _opening = self.sessions.opening();
        let caller = header
            .sender()
            .ok_or_else(|| Refusal::Unauthorized("the caller has no unique bus name".to_owned()))?;
        match rikka_bus::polkit::authorize(connection, Some(caller), ACTION, AUTHORIZATION_TIMEOUT)
            .await
        {
            Ok(true) => {}
            Ok(false) => return Err(Refusal::Unauthorized("authorization denied".to_owned())),
            Err(error) => return Err(Refusal::Failed(error.to_string())),
        }

        let owner = OwnedUniqueName::from(caller.to_owned());
        let path = self.sessions.admit(owner.clone())?;
        let session = Session::new(owner.clone(), path.clone(), self.sessions.clone());
        if let Err(error) = server.at(&path, session).await {
            self.sessions.release(&path);
            return Err(Refusal::Failed(error.to_string()));
        }
        if !still_connected(connection, &owner).await {
            self.sessions.release(&path);
            server
                .remove::<Session, _>(&path)
                .await
                .map_err(|error| Refusal::Failed(error.to_string()))?;
            return Err(Refusal::Failed(
                "the caller left before its session opened".to_owned(),
            ));
        }
        Ok(path)
    }
}

async fn still_connected(connection: &Connection, owner: &OwnedUniqueName) -> bool {
    let Ok(bus) = DBusProxy::new(connection).await else {
        return true;
    };
    bus.name_has_owner(BusName::from(owner.as_ref()))
        .await
        .unwrap_or(true)
}
