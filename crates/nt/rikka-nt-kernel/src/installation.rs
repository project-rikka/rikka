use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rikka_nt_abi::NtStatus;
use rikka_nt_ring0_abi::Release;

use crate::error::{Error, Result};
use crate::registry::{KeyValue, Registry};
use crate::security::Sid;
use crate::session::{RegistryRoot, RegistryValue, ValueData};
use crate::shared_data::UNIX_EPOCH_IN_TICKS;
use crate::text::{from_utf16_bytes_lossy, to_utf16_bytes};

const STRING: u32 = 1;
const BYTES: u32 = 3;
const NUMBER: u32 = 4;
const LONG_NUMBER: u32 = 11;
const COMPUTER_NAME_LIMIT: usize = 15;

pub(crate) const DRIVE_OF_IMAGE: &str = "X:";
pub(crate) const PATHS_OF_IMAGE: [&str; 2] = [
    "\\REGISTRY\\MACHINE\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\AppCompatFlags\\\
     SdbUpdates\\ManifestedMergeStubSdbs",
    "\\REGISTRY\\MACHINE\\SYSTEM\\ControlSet001\\Control\\CI\\NGEN",
];

pub(crate) type Setting = (String, String, u32, Vec<u8>);

const WINDOWS: &str = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion";

fn fact_of_windows(registry: &Registry, name: &'static str) -> Result<KeyValue> {
    let value = registry.open(None, &key(WINDOWS))?.value(name);
    value.ok_or(Error::Setting(name))
}

fn text_of_windows(registry: &Registry, name: &'static str) -> Result<String> {
    let text = from_utf16_bytes_lossy(&fact_of_windows(registry, name)?.data);
    Ok(text.trim_end_matches('\0').to_owned())
}

pub(crate) fn build(registry: &Registry) -> Result<u16> {
    const NAME: &str = "CurrentBuildNumber";
    let number = text_of_windows(registry, NAME)?.parse();
    number.map_err(|_| Error::Setting(NAME))
}

pub(crate) fn release(registry: &Registry) -> Result<Release> {
    const REVISION: &str = "UBR";
    let revision = fact_of_windows(registry, REVISION)?.number();
    Ok(Release::new(
        build(registry)?.into(),
        revision.ok_or(Error::Setting(REVISION))?,
        &text_of_windows(registry, "BuildLab")?,
        &text_of_windows(registry, "BuildLabEx")?,
    ))
}

pub(crate) fn count_boot(registry: &Registry) -> Result<u32, NtStatus> {
    const PATH: &str = "SYSTEM\\ControlSet001\\Control\\Session Manager\\Memory Management\\\
                        PrefetchParameters";
    const NAME: &str = "BootId";
    let (key, _) = registry.create(None, &key(PATH), false, "")?;
    let last = key.value(NAME).and_then(|value| value.number());
    let id = last.unwrap_or_default().wrapping_add(1);
    registry.set_value(&key, NAME.to_owned(), NUMBER, id.to_le_bytes().to_vec())?;
    Ok(id)
}

pub(crate) fn computer_name() -> String {
    let name = rustix::system::uname();
    let name = name.nodename().to_string_lossy();
    let name = name
        .chars()
        .filter(|letter| letter.is_ascii_alphanumeric() || *letter == '-')
        .take(COMPUTER_NAME_LIMIT)
        .collect::<String>();
    if name.is_empty() {
        "RIKKA".to_owned()
    } else {
        name.to_ascii_uppercase()
    }
}

fn key(path: &str) -> String {
    format!("\\REGISTRY\\MACHINE\\{path}")
}

pub(crate) fn text(path: &str, name: &str, text: &str) -> Setting {
    let text = to_utf16_bytes(&format!("{text}\0"));
    (key(path), name.to_owned(), STRING, text)
}

pub(crate) fn chosen(values: &[RegistryValue], person: Option<&Sid>) -> Vec<Setting> {
    let setting = |value: &RegistryValue| {
        let path = match value.root {
            RegistryRoot::Machine => key(&value.key),
            RegistryRoot::Person => {
                format!("\\REGISTRY\\USER\\{}\\{}", person?.to_text(), value.key)
            }
        };
        let (kind, data) = match &value.data {
            ValueData::Text(text) => (STRING, to_utf16_bytes(&format!("{text}\0"))),
            ValueData::Bytes(bytes) => (BYTES, bytes.clone()),
            ValueData::Number(number) => (NUMBER, number.to_le_bytes().to_vec()),
        };
        Some((path, value.name.to_owned(), kind, data))
    };
    values.iter().filter_map(setting).collect()
}

pub(crate) fn completion() -> Vec<Setting> {
    const SETUP: &str = "SYSTEM\\Setup";
    const STATES: &str = "SYSTEM\\ControlSet001\\Control\\Notifications\\Data";
    const MET_PERSON: [&str; 2] = ["41960B29A3BC0C75", "0D83063EA3BC2475"];
    const HAPPENED: [u32; 2] = [1, 1];
    let none = 0u32.to_le_bytes().to_vec();
    let number = |name: &str| (key(SETUP), name.to_owned(), NUMBER, none.clone());
    let state = |name: &str| {
        let data = HAPPENED.map(u32::to_le_bytes).concat();
        (key(STATES), name.to_owned(), BYTES, data)
    };
    let mut settings = vec![
        number("OOBEInProgress"),
        number("SetupPhase"),
        number("SetupType"),
        number("SystemSetupInProgress"),
        text(SETUP, "CmdLine", ""),
        text(
            "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Setup\\State",
            "ImageState",
            "IMAGE_STATE_COMPLETE",
        ),
    ];
    settings.extend(MET_PERSON.map(state));
    settings
}

fn blank_passwords() -> Setting {
    let path = key("SYSTEM\\ControlSet001\\Control\\Lsa");
    let name = "LimitBlankPasswordUse".to_owned();
    (path, name, NUMBER, 0u32.to_le_bytes().to_vec())
}

fn no_host_of_taskbar() -> Setting {
    const WHEN_ASKED: u32 = 0;
    let path = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Shell\\ShellUIHosts\\ShellHost";
    let data = WHEN_ASKED.to_le_bytes().to_vec();
    (key(path), "LaunchPolicy".to_owned(), NUMBER, data)
}

fn printers_for_this_machine_alone() -> Setting {
    const REFUSED: u32 = 2;
    let path = key("SOFTWARE\\Policies\\Microsoft\\Windows NT\\Printers");
    let name = "RegisterSpoolerRemoteRpcEndPoint".to_owned();
    (path, name, NUMBER, REFUSED.to_le_bytes().to_vec())
}

pub(crate) const IN_CONTAINER: &str = "DevApiIsRunningInVM";

fn sound_without_service() -> [Setting; 2] {
    const PATH: &str = "Microsoft\\Windows\\CurrentVersion\\Audio";
    ["SOFTWARE", "SOFTWARE\\WOW6432Node"].map(|root| {
        let path = key(&format!("{root}\\{PATH}"));
        (
            path,
            IN_CONTAINER.to_owned(),
            NUMBER,
            1u32.to_le_bytes().to_vec(),
        )
    })
}

fn direct_drawing() -> Setting {
    let path = key("SOFTWARE\\WOW6432Node\\Microsoft\\Direct3D");
    let name = "DisableThreadedDDI".to_owned();
    (path, name, NUMBER, 1u32.to_le_bytes().to_vec())
}

pub(crate) fn installed_at(folder: &Path) -> SystemTime {
    folder
        .metadata()
        .and_then(|metadata| metadata.created().or_else(|_| metadata.modified()))
        .unwrap_or(UNIX_EPOCH)
}

fn to_ticks(since: Duration) -> i64 {
    since.as_nanos() as i64 / 100 + UNIX_EPOCH_IN_TICKS
}

pub(crate) fn newest_framework() -> Vec<Setting> {
    let one = 1u32.to_le_bytes().to_vec();
    let framework = |view: &str| {
        let path = format!("SOFTWARE\\{view}Microsoft\\.NETFramework");
        let name = "OnlyUseLatestCLR".to_owned();
        (key(&path), name, NUMBER, one.clone())
    };
    vec![framework(""), framework("Wow6432Node\\")]
}

pub(crate) fn settings(installed: SystemTime) -> Vec<Setting> {
    const NAMES: &str = "SYSTEM\\ControlSet001\\Control\\ComputerName";
    let computer = computer_name();
    let mut settings = vec![
        blank_passwords(),
        direct_drawing(),
        no_host_of_taskbar(),
        printers_for_this_machine_alone(),
        text(WINDOWS, "CurrentType", "Multiprocessor Free"),
        text(&format!("{NAMES}\\ComputerName"), "ComputerName", &computer),
        text(
            &format!("{NAMES}\\ActiveComputerName"),
            "ComputerName",
            &computer,
        ),
    ];
    let since = installed.duration_since(UNIX_EPOCH).unwrap_or_default();
    settings.push((
        key(WINDOWS),
        "InstallDate".to_owned(),
        NUMBER,
        (since.as_secs() as u32).to_le_bytes().to_vec(),
    ));
    settings.push((
        key(WINDOWS),
        "InstallTime".to_owned(),
        LONG_NUMBER,
        to_ticks(since).to_le_bytes().to_vec(),
    ));
    settings.extend(sound_without_service());
    settings
}
