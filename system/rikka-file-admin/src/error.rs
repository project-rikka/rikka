use rikka_file_admin_protocol::SERVICE;

#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error("failed to connect to the system bus: {0}")]
    Bus(#[source] zbus::Error),
    #[error("failed to acquire {SERVICE} on the system bus: {0}")]
    NameRequest(#[source] zbus::Error),
    #[error("failed to follow departures on the system bus: {0}")]
    Departures(#[source] zbus::Error),
}

pub(crate) type Result<T, E = Error> = std::result::Result<T, E>;
