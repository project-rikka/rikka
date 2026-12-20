use std::collections::HashMap;

use zbus::Connection;
use zbus::{ObjectPath, Variant};

use crate::error::{Error, Result};
use crate::request::Request;
use crate::session::discovery::Step;
use crate::session::proxies::{AdapterProxy, DeviceProxy};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Started {
    Fresh,
    AlreadyHeld,
}

pub(crate) fn perform(connection: &Connection, request: Request) -> Result<()> {
    match request {
        Request::Power(id, on) => {
            zbus::block_on(adapter(connection, id.as_str())?.set_powered(on))?
        }
        Request::Discoverable(id, on) => {
            zbus::block_on(adapter(connection, id.as_str())?.set_discoverable(on))?;
        }
        Request::Pairable(id, on) => {
            zbus::block_on(adapter(connection, id.as_str())?.set_pairable(on))?
        }
        Request::Rename(id, name) => {
            zbus::block_on(adapter(connection, id.as_str())?.set_alias(&name))?
        }
        Request::Scan(..) => unreachable!("the session keeps discovery itself"),
        Request::Pair(id) => zbus::block_on(device(connection, id.as_str())?.pair())?,
        Request::Cancel(id) => zbus::block_on(device(connection, id.as_str())?.cancel_pairing())?,
        Request::Connect(id) => zbus::block_on(device(connection, id.as_str())?.connect())?,
        Request::Disconnect(id) => zbus::block_on(device(connection, id.as_str())?.disconnect())?,
        Request::Trust(id, on) => zbus::block_on(device(connection, id.as_str())?.set_trusted(on))?,
        Request::Block(id, on) => zbus::block_on(device(connection, id.as_str())?.set_blocked(on))?,
        Request::Label(id, name) => {
            zbus::block_on(device(connection, id.as_str())?.set_alias(&name))?
        }
        Request::Forget(id) => forget(connection, id.as_str())?,
    }
    Ok(())
}

pub(crate) fn discover(connection: &Connection, step: &Step) -> Result<()> {
    let adapter = adapter(connection, step.adapter().as_str())?;
    match step {
        Step::Begin(_) => {
            filter(&adapter);
            start(&adapter)?;
        }
        Step::Confirm(_) => {
            if start(&adapter)? == Started::Fresh {
                filter(&adapter);
            }
        }
        Step::End(_) => zbus::block_on(adapter.stop_discovery())?,
    }
    Ok(())
}

fn start(adapter: &AdapterProxy<'_>) -> Result<Started> {
    match zbus::block_on(adapter.start_discovery()).map_err(Error::from) {
        Ok(()) => Ok(Started::Fresh),
        Err(Error::InProgress) => Ok(Started::AlreadyHeld),
        Err(error) => Err(error),
    }
}

fn filter(adapter: &AdapterProxy<'_>) {
    if let Err(error) = zbus::block_on(adapter.set_discovery_filter(HashMap::from([
        ("Transport", Variant::from("auto")),
        ("DuplicateData", Variant::from(true)),
    ]))) {
        tracing::debug!(%error, "SetDiscoveryFilter failed, discovering unfiltered");
    }
}

fn forget(connection: &Connection, path: &str) -> Result<()> {
    let device = device(connection, path)?;
    let adapter = zbus::block_on(device.adapter())?;
    zbus::block_on(self::adapter(connection, adapter.as_str())?.remove_device(&object(path)?))?;
    Ok(())
}

fn adapter(connection: &Connection, path: &str) -> Result<AdapterProxy<'static>> {
    Ok(zbus::block_on(
        AdapterProxy::builder(connection)
            .path(path.to_owned())
            .build(),
    )?)
}

fn device(connection: &Connection, path: &str) -> Result<DeviceProxy<'static>> {
    Ok(zbus::block_on(
        DeviceProxy::builder(connection)
            .path(path.to_owned())
            .build(),
    )?)
}

fn object(path: &str) -> Result<ObjectPath<'static>> {
    Ok(ObjectPath::try_from(path.to_owned())?)
}
