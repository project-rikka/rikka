use std::time::Duration;

use async_io::Timer;
use futures_util::StreamExt as _;
use futures_util::future::{Either, select};
use rikka_file_admin_protocol::{OBJECT, SERVICE};
use zbus::connection::Builder;
use zbus::fdo::DBusProxy;
use zbus::{Connection, names::BusName};

use crate::error::{Error, Result};
use crate::root::Root;
use crate::session::Session;
use crate::sessions::Sessions;

const IDLE_CHECK: Duration = Duration::from_secs(30);

pub(crate) async fn run() -> Result<()> {
    let sessions = Sessions::default();
    let connection = Builder::system()
        .map_err(Error::Bus)?
        .name(SERVICE)
        .and_then(|builder| builder.serve_at(OBJECT, Root::new(sessions.clone())))
        .map_err(Error::NameRequest)?
        .build()
        .await
        .map_err(Error::NameRequest)?;

    let bus = DBusProxy::new(&connection)
        .await
        .map_err(Error::Departures)?;
    let mut departures = bus
        .receive_name_owner_changed()
        .await
        .map_err(Error::Departures)?;

    let mut checks = Timer::interval(IDLE_CHECK);
    let mut idle_before = false;
    loop {
        match select(departures.next(), checks.next()).await {
            Either::Left((Some(changed), _)) => match changed.args() {
                Ok(args) => {
                    if let (BusName::Unique(name), None) = (args.name(), args.new_owner().as_ref())
                    {
                        close_sessions_of(&connection, &sessions, name.as_str()).await;
                    }
                }
                Err(error) => eprintln!("failed to read NameOwnerChanged: {error}"),
            },
            Either::Left((None, _)) => return Ok(()),
            Either::Right(_) => {
                let idle = sessions.is_idle();
                if idle && idle_before {
                    return Ok(());
                }
                idle_before = idle;
            }
        }
    }
}

async fn close_sessions_of(connection: &Connection, sessions: &Sessions, owner: &str) {
    for path in sessions.owned_by(owner) {
        sessions.release(&path);
        if let Err(error) = connection.object_server().remove::<Session, _>(&path).await {
            eprintln!("failed to close session {path}: {error}");
        }
    }
}
