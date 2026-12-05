use std::collections::HashMap;

use windows_prefix::WINDOWS_USER;

const SYSTEM_DRIVE: &str = "C:";

pub(crate) fn shortcut_environment() -> HashMap<String, String> {
    let profile = format!("{SYSTEM_DRIVE}\\users\\{WINDOWS_USER}");
    [
        ("SystemDrive", SYSTEM_DRIVE.to_owned()),
        ("SystemRoot", format!("{SYSTEM_DRIVE}\\windows")),
        ("ProgramFiles", format!("{SYSTEM_DRIVE}\\Program Files")),
        (
            "ProgramFiles(x86)",
            format!("{SYSTEM_DRIVE}\\Program Files (x86)"),
        ),
        ("ProgramData", format!("{SYSTEM_DRIVE}\\ProgramData")),
        ("PUBLIC", format!("{SYSTEM_DRIVE}\\users\\Public")),
        ("APPDATA", format!("{profile}\\AppData\\Roaming")),
        ("LOCALAPPDATA", format!("{profile}\\AppData\\Local")),
        ("USERPROFILE", profile),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_owned(), value))
    .collect()
}
