use std::fs;
use std::io;
use std::time::{Duration, Instant};

use rikka_nt_abi::{Guid, NtStatus};

use crate::cpu::{User, call_function};
use crate::security::Token;
use crate::session::Session;
use crate::stations::let_person_in;
use crate::user_calls::UserCalls;
use crate::volume::Volume;

const FOLDER: &str = "Windows\\SystemApps";
const LAID_OUT: &str = "person.apps";
const LIMIT: Duration = Duration::from_secs(20);

fn families(volume: &Volume) -> Vec<String> {
    let folders = volume.layers().entries(&volume.resolve(FOLDER));
    let names = folders
        .into_iter()
        .flatten()
        .filter_map(|folder| folder.name.into_string().ok());
    let mut families: Vec<_> = names.filter(|name| name.contains('_')).collect();
    families.sort_unstable();
    families
}

pub(crate) fn are_laid_out(volume: &Volume) -> bool {
    let families = families(volume);
    let known = fs::read_to_string(volume.resolve(LAID_OUT)).unwrap_or_default();
    known.lines().eq(&families)
}

fn remember(volume: &Volume) -> io::Result<()> {
    fs::write(volume.resolve(LAID_OUT), families(volume).join("\n"))
}

pub(crate) fn lay_out() -> u32 {
    let volume = &Session::current().volume;
    if let Err(status) = lay_out_all(&families(volume)) {
        tracing::error!(%status, "failed to lay out apps");
        return status.0;
    }
    match remember(volume) {
        Ok(()) => NtStatus::SUCCESS.0,
        Err(error) => {
            tracing::error!("failed to remember apps: {error}");
            NtStatus::UNSUCCESSFUL.0
        }
    }
}

fn lay_out_all(families: &[String]) -> Result<(), NtStatus> {
    const READINESS: Guid = Guid::new("c980e4c2-c178-4572-935d-a8a429884806");
    const I_READINESS: Guid = Guid::new("29b6a139-cf48-4840-8d2f-e08c7c949b44");
    const ENTER_LOGON_PHASE: usize = 9;
    const FIRST_PHASE: u64 = 0;
    const ANY_SERVICE: u64 = u32::MAX as u64;
    const USUAL: u64 = 0;
    const LENDS_IDENTITY: u64 = 3;
    const CURRENT_USER: u64 = 0x8000_0001;
    const READ: u64 = 0x2_0019;
    const WITH_SUBKEYS: u64 = 1;
    const NAMES: u64 = 1;
    const SIGNALED: u32 = 0;
    let calls = UserCalls::new()?;
    let com = calls.load("combase.dll")?;
    let system = calls.load("kernelbase.dll")?;
    calls.request(com, "CoInitializeEx", &[0, 0])?;
    let security = [0, ANY_SERVICE, 0, 0, USUAL, LENDS_IDENTITY, 0, 0, 0];
    calls.request(com, "CoInitializeSecurity", &security)?;
    let opened = calls.space(8)?;
    let path = calls.text("Software\\Classes\\Local Settings")?;
    let arguments = [CURRENT_USER, path, 0, 0, 0, READ, 0, opened, 0];
    let error = calls.call(system, "RegCreateKeyExW", &arguments)? as u32;
    if error != 0 {
        tracing::error!(error, "no settings of apps");
        return Err(NtStatus::UNSUCCESSFUL);
    }
    let key = User::<u64>::new(opened).read()?;
    let changed = calls.expect(system, "CreateEventW", &[0, 0, 0, 0])?;
    let [watch, wait] = [
        calls.address(system, "RegNotifyChangeKeyValue")?,
        calls.address(system, "WaitForSingleObject")?,
    ];
    let_person_in()?;
    Session::current().logon.ensure_announced();
    let readiness = calls.instance(&READINESS, &I_READINESS)?;
    readiness.request(ENTER_LOGON_PHASE, &[FIRST_PHASE])?;
    let end = Instant::now() + LIMIT;
    loop {
        call_function(watch, &[key, WITH_SUBKEYS, NAMES, changed, 1])?;
        if has_all(families)? {
            return Ok(());
        }
        let left = end.saturating_duration_since(Instant::now());
        if call_function(wait, &[changed, left.as_millis() as u64])? as u32 != SIGNALED {
            return Err(NtStatus::TIMEOUT);
        }
    }
}

fn has_all(families: &[String]) -> Result<bool, NtStatus> {
    const PACKAGES: &str = "Local Settings\\Software\\Microsoft\\Windows\\CurrentVersion\\\
        AppModel\\Repository\\Packages";
    let person = Token::person().user().to_text();
    let path = format!("\\REGISTRY\\USER\\{person}_Classes\\{PACKAGES}");
    let packages = match Session::current().registry.open(None, &path) {
        Ok(packages) => packages.subkey_names()?,
        Err(NtStatus::OBJECT_NAME_NOT_FOUND | NtStatus::OBJECT_PATH_NOT_FOUND) => return Ok(false),
        Err(status) => return Err(status),
    };
    let is_there = |family: &String| {
        let (name, maker) = family.split_once('_').unwrap_or((family, ""));
        packages.iter().any(|package| {
            let mut parts = package.split('_');
            let found = (parts.next(), parts.next_back());
            matches!(found, (Some(known), Some(by))
                if known.eq_ignore_ascii_case(name) && by.eq_ignore_ascii_case(maker))
        })
    };
    Ok(families.iter().all(is_there))
}
