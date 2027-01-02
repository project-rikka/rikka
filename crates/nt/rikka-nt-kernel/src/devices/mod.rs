mod cng;
pub(crate) mod console;
mod counters;
mod filtering;
mod instrumentation;
pub(crate) mod lending;
pub(crate) mod mailslot;
mod mounts;
mod multimedia;
pub(crate) mod network;
pub(crate) mod pipe;
mod plug;
pub(crate) mod secrets;
mod sharing;
mod socket;
pub(crate) mod storage;

pub use cng::fill_random;
use std::any::Any;
use std::fmt;
use std::sync::Arc;

use rikka_nt_abi::NtStatus;

use crate::drives::Drive;
use crate::files::DIRECTORY_FILE;
use crate::io::{Progress, Request};
use crate::objects::Object;
use crate::services::Fields;

#[derive(Debug)]
pub(crate) struct Control {
    pub(crate) code: u32,
    pub(crate) input: Vec<u8>,
    pub(crate) raw_input: u64,
    pub(crate) input_len: usize,
    pub(crate) capacity: usize,
}

#[derive(Debug, Default)]
pub(crate) struct Opening {
    pub(crate) access: u32,
    pub(crate) sharing: u32,
    pub(crate) disposition: u32,
    pub(crate) options: u32,
    pub(crate) attributes: Vec<(String, Vec<u8>)>,
}

impl Opening {
    fn is_directory(&self) -> bool {
        self.options & DIRECTORY_FILE != 0
    }

    fn attribute(&self, name: &str) -> Option<&[u8]> {
        let mut attributes = self.attributes.iter();
        let found = attributes.find(|(known, _)| known.eq_ignore_ascii_case(name));
        found.map(|(_, value)| value.as_slice())
    }
}

pub(crate) trait Device: Any + fmt::Debug + Send + Sync {
    fn kind(&self) -> u32 {
        const UNKNOWN: u32 = 0x22;
        UNKNOWN
    }

    fn driver_file(&self) -> Option<u64> {
        None
    }

    fn control(&self, _call: Control, _request: &Arc<Request>) -> Result<Progress, NtStatus> {
        Err(NtStatus::INVALID_DEVICE_REQUEST)
    }

    fn read(&self, _request: &Arc<Request>) -> Result<Progress, NtStatus> {
        Err(NtStatus::INVALID_DEVICE_REQUEST)
    }

    fn write(&self, _bytes: Vec<u8>, _request: &Arc<Request>) -> Result<Progress, NtStatus> {
        Err(NtStatus::INVALID_DEVICE_REQUEST)
    }

    fn query(&self, _class: u32) -> Option<Fields> {
        None
    }

    fn set(&self, _class: u32, _bytes: &[u8]) -> Result<(), NtStatus> {
        Err(NtStatus::INVALID_INFO_CLASS)
    }

    fn open(&self, _name: &str, _opening: &Opening) -> Result<Arc<dyn Device>, NtStatus> {
        Err(NtStatus::OBJECT_NAME_NOT_FOUND)
    }

    fn signal(&self) -> Option<&Arc<Object>> {
        None
    }

    fn drive(&self) -> Option<&Arc<Drive>> {
        None
    }

    fn instance(&self) -> Option<String> {
        None
    }

    fn close(&self) {}
}

pub(crate) fn open(name: &str, opening: &Opening) -> Result<Arc<dyn Device>, NtStatus> {
    if let Some(volume) = storage::open_volume(name) {
        return Ok(volume);
    }
    let folded = name.to_ascii_lowercase();
    let path = folded
        .strip_prefix("\\??\\")
        .or(folded.strip_prefix("\\device\\"));
    match path.unwrap_or(&folded) {
        "cng" => Ok(Arc::new(cng::Cryptography)),
        "ksecdd" => Ok(Arc::new(secrets::Secrets)),
        "mountpointmanager" => Ok(Arc::new(mounts::Mounts)),
        "nsi" => Ok(network::open()),
        "pcwdrv" => Ok(Arc::new(counters::Counters)),
        "wmidatadevice" => Ok(Arc::new(instrumentation::Instrumentation)),
        name if sharing::is_known(name) => Ok(sharing::open(name)),
        path if path == "afd" || path.starts_with("afd\\") => socket::open(opening),
        "conin$" => console::open("currentin", opening),
        "conout$" => console::open("currentout", opening),
        "con" => console::open("console", opening),
        path => {
            if let Some(opened) = crate::drivers::current().open(name, opening) {
                return opened;
            }
            if let Some(name) = path.strip_prefix("mailslot\\") {
                return mailslot::open(name, opening);
            }
            if let Some(name) = path.strip_prefix("condrv\\") {
                return console::open(name, opening);
            }
            if let Some(name) = path.strip_prefix("mmcss\\") {
                return multimedia::open(name, opening);
            }
            if let Some(opened) = storage::open(path) {
                return opened;
            }
            if let Some(opened) = plug::open(path) {
                return opened;
            }
            if let Some(opened) = filtering::open(path) {
                return Ok(opened);
            }
            let pipe = path
                .strip_prefix("namedpipe")
                .or(path.strip_prefix("pipe"))
                .ok_or(NtStatus::OBJECT_NAME_NOT_FOUND)?;
            pipe::PipeFolder::default().open(pipe.trim_start_matches('\\'), opening)
        }
    }
}

pub(crate) const BUILT_IN_DEVICES: [&str; 3] = ["Mailslot", "NamedPipe", "Null"];

pub(crate) const BUILT_IN_DRIVERS: [(&str, &[&str]); 2] = [
    (
        "\\Driver",
        &[
            "AFD", "Beep", "CNG", "condrv", "KSecDD", "KSecPkg", "MMCSS", "mpsdrv", "NDIS",
            "NetBIOS", "NetBT", "nsiproxy", "Null", "pcw", "Tcpip", "Tcpip6", "tdx",
        ],
    ),
    (
        "\\FileSystem",
        &[
            "bowser", "FltMgr", "mrxsmb", "mrxsmb20", "Msfs", "Mup", "Npfs", "rdbss", "srv2",
            "srvnet",
        ],
    ),
];

pub(crate) fn is_built_in(driver: &str) -> bool {
    let mut drivers = BUILT_IN_DRIVERS.iter().flat_map(|(_, drivers)| *drivers);
    drivers.any(|known| known.eq_ignore_ascii_case(driver))
}
