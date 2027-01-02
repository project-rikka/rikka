use rikka_nt_files::folded;

const FALLBACK_LANGUAGE: &str = "EN-US";

const UNNEEDED: [&str; 33] = [
    "INETPUB",
    "PERFLOGS",
    "PROGRAM FILES\\WINDOWS DEFENDER",
    "PROGRAM FILES\\WINDOWS DEFENDER ADVANCED THREAT PROTECTION",
    "PROGRAM FILES\\WINDOWSAPPS",
    "PROGRAM FILES (X86)\\MICROSOFT\\EDGE",
    "PROGRAM FILES (X86)\\MICROSOFT\\EDGECORE",
    "PROGRAM FILES (X86)\\WINDOWS DEFENDER",
    "PROGRAMDATA\\MICROSOFT\\WINDOWS DEFENDER",
    "RECOVERY",
    "WINDOWS\\BOOT",
    "WINDOWS\\INBOXAPPS",
    "WINDOWS\\PROVISIONING",
    "WINDOWS\\SECUREBOOT",
    "WINDOWS\\SERVICING\\EDITIONS",
    "WINDOWS\\SERVICING\\FODMETADATA",
    "WINDOWS\\SERVICING\\PACKAGES",
    "WINDOWS\\SERVICING\\SESSIONS",
    "WINDOWS\\SYSTEM32\\BOOT",
    "WINDOWS\\SYSTEM32\\DRIVERSTORE",
    "WINDOWS\\SYSTEM32\\MICROSOFT-EDGE-WEBVIEW",
    "WINDOWS\\SYSTEM32\\MIGWIZ",
    "WINDOWS\\SYSTEM32\\NTKRLA57.EXE",
    "WINDOWS\\SYSTEM32\\ONEDRIVESETUP.EXE",
    "WINDOWS\\SYSTEM32\\OOBE",
    "WINDOWS\\SYSTEM32\\RECOVERY",
    "WINDOWS\\SYSTEM32\\SECUREBOOTUPDATES",
    "WINDOWS\\SYSTEM32\\SYSPREP",
    "WINDOWS\\SYSWOW64\\ONEDRIVESETUP.EXE",
    "WINDOWS\\WINSXS\\BACKUP",
    "WINDOWS\\WINSXS\\CATALOGS",
    "WINDOWS\\WINSXS\\SETTINGSMANIFESTS",
    "WINDOWS\\WUMODELS",
];

const SYSTEM_APPS: &str = "WINDOWS\\SYSTEMAPPS";
const SIGN_IN_APPS: [&str; 4] = [
    "MICROSOFT.AAD.BROKERPLUGIN_CW5N1H2TXYEWY",
    "MICROSOFT.ACCOUNTSCONTROL_CW5N1H2TXYEWY",
    "MICROSOFT.WINDOWS.CLOUDEXPERIENCEHOST_CW5N1H2TXYEWY",
    "SHARED",
];

const SHARED_OF_APPS: &str = "WINDOWS\\SYSTEMAPPS\\SHARED";
const WEB_VIEW: &str = "WEBVIEW2SDK";

const ASSEMBLIES: [&str; 2] = ["WINDOWS\\WINSXS", "WINDOWS\\WINSXS\\MANIFESTS"];
const SERVICED: [&str; 3] = ["31BF3856AD364E35", "B03F5F7F11D50A3A", "B77A5C561934E089"];

const INSTALLER: &str = "MICROSOFT-WINDOWS-SERVICINGSTACK";

/// Which files of an image to take.
#[derive(Clone, Debug)]
pub struct Selection {
    languages: [String; 2],
}

fn is_language(name: &str) -> bool {
    let mut parts = name.split('-');
    let is_letters = |part: &str, lens: &[usize]| {
        lens.contains(&part.len()) && part.bytes().all(|letter| letter.is_ascii_uppercase())
    };
    let Some(language) = parts.next().filter(|part| is_letters(part, &[2, 3])) else {
        return false;
    };
    let mut place = parts.next();
    if language == "QPS" {
        return place.is_some();
    }
    if place.is_some_and(|script| is_letters(script, &[4])) {
        place = parts.next();
    }
    place.is_some_and(|place| {
        is_letters(place, &[2])
            || place.len() == 3 && place.bytes().all(|digit| digit.is_ascii_digit())
    })
}

impl Selection {
    /// Takes what programs need in a language.
    pub fn new(language: &str) -> Self {
        Self {
            languages: [folded(language), FALLBACK_LANGUAGE.to_owned()],
        }
    }

    fn knows(&self, language: &str) -> bool {
        self.languages.iter().any(|known| known == language)
    }

    /// Whether to take a file or folder, whose path starts at the drive with a
    /// backslash. Nothing is taken from folders that are not.
    pub fn keeps(&self, path: &str, is_directory: bool) -> bool {
        let path = folded(path.trim_start_matches('\\'));
        if UNNEEDED.contains(&path.as_str()) {
            return false;
        }
        let Some((folder, name)) = path.rsplit_once('\\') else {
            return true;
        };
        if ASSEMBLIES.contains(&folder) {
            return self.keeps_assembly(name);
        }
        if folder == SYSTEM_APPS {
            return SIGN_IN_APPS.contains(&name);
        }
        if folder == SHARED_OF_APPS {
            return name == WEB_VIEW;
        }
        !is_directory || !is_language(name) || self.knows(name)
    }

    fn keeps_assembly(&self, name: &str) -> bool {
        const NEUTRAL: &str = "NONE";
        let mut parts = name.rsplit('_').skip(1);
        let (Some(language), Some(_), Some(key), Some(own)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return true;
        };
        let is_known = language == NEUTRAL || self.knows(language);
        is_known && (own == INSTALLER || !SERVICED.contains(&key))
    }
}
