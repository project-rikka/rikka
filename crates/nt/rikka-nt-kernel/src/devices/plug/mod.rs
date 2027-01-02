mod arrivals;
mod changes;
mod configuration;
mod controller;
mod database;
mod input;
mod matches;
mod ndr;
mod queries;
mod reports;
mod software;

use std::sync::Arc;

use rikka_nt_abi::NtStatus;

use super::Device;
use crate::hardware::Behind;
use crate::session::Session;

fn behind(path: &str) -> Result<Behind, NtStatus> {
    const FIRST_PLACE: &str = "\\0";
    let hardware = &Session::current().hardware;
    let found = hardware.behind(path);
    let Some(device) = path.strip_suffix(FIRST_PLACE) else {
        return found;
    };
    match hardware.behind(device) {
        Ok(behind @ Behind::Controller(_)) => Ok(behind),
        _ => found,
    }
}

pub(super) fn open(path: &str) -> Option<Result<Arc<dyn Device>, NtStatus>> {
    Some(match path {
        "deviceapi\\cmapi" => Ok(Arc::new(configuration::Configuration)),
        "deviceapi\\cmnotify" => Ok(arrivals::Arrivals::open()),
        "deviceapi\\dev\\query" => Ok(queries::Query::open()),
        "deviceapi\\swdevice" => Ok(Arc::new(software::Software::default())),
        path if path.contains("#{") => match behind(path) {
            Ok(Behind::Reports(gamepad)) => Ok(reports::Reports::open(gamepad)),
            Ok(Behind::Controller(gamepad)) => Ok(controller::Controller::open(gamepad)),
            Ok(Behind::Disk(disk)) => Ok(super::storage::open_disk(&disk)),
            Ok(Behind::Nothing) => Err(NtStatus::ACCESS_DENIED),
            Err(status) => Err(status),
        },
        _ => return None,
    })
}
