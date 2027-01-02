use crate::hardware::Processor;
use crate::installation::computer_name;
use crate::preferences::Preferences;
use crate::registry::Key;
use crate::session::Session;
use crate::text::from_utf16_bytes;

pub(crate) const VARIABLES_OF_MACHINE: &str =
    "\\REGISTRY\\MACHINE\\SYSTEM\\ControlSet001\\Control\\Session Manager\\Environment";

const FOLDERS: [(&str, &str); 11] = [
    ("ALLUSERSPROFILE", "C:\\ProgramData"),
    ("CommonProgramFiles", "C:\\Program Files\\Common Files"),
    (
        "CommonProgramFiles(x86)",
        "C:\\Program Files (x86)\\Common Files",
    ),
    ("CommonProgramW6432", "C:\\Program Files\\Common Files"),
    ("ProgramData", "C:\\ProgramData"),
    ("ProgramFiles", "C:\\Program Files"),
    ("ProgramFiles(x86)", "C:\\Program Files (x86)"),
    ("ProgramW6432", "C:\\Program Files"),
    ("PUBLIC", "C:\\Users\\Public"),
    ("SystemDrive", "C:"),
    ("SystemRoot", "C:\\Windows"),
];

const SYSTEM_PROFILE: [(&str, &str); 3] = [
    (
        "APPDATA",
        "C:\\Windows\\System32\\config\\systemprofile\\AppData\\Roaming",
    ),
    (
        "LOCALAPPDATA",
        "C:\\Windows\\System32\\config\\systemprofile\\AppData\\Local",
    ),
    (
        "USERPROFILE",
        "C:\\Windows\\System32\\config\\systemprofile",
    ),
];

#[derive(Debug, Default)]
pub(crate) struct Variables(Vec<(String, String)>);

impl Variables {
    pub(crate) fn of_session(session: &Session, chosen: Option<&Preferences>) -> Self {
        let mut variables = Self::default();
        for (name, value) in FOLDERS {
            variables.set(name, value.to_owned());
        }
        let computer = computer_name();
        let machine = session.registry.open(None, VARIABLES_OF_MACHINE).ok();
        if let Some(chosen) = chosen {
            let profile = session.profile.environment();
            for (name, value) in &profile {
                variables.set(name, value.clone());
            }
            variables.take(machine.as_deref());
            for (name, value) in profile {
                variables.set(name, value);
            }
            let own = session.person.get().and_then(|person| {
                let path = format!("\\REGISTRY\\USER\\{}\\Environment", person.to_text());
                session.registry.open(None, &path).ok()
            });
            variables.take(own.as_deref());
            variables.choose(chosen);
            variables.set("LOGONSERVER", format!("\\\\{computer}"));
            variables.set("SESSIONNAME", "Console".to_owned());
            for name in ["USERDOMAIN", "USERDOMAIN_ROAMINGPROFILE"] {
                variables.set(name, computer.clone());
            }
        } else {
            for (name, value) in SYSTEM_PROFILE {
                variables.set(name, value.to_owned());
            }
            variables.take(machine.as_deref());
        }
        variables.set("COMPUTERNAME", computer);
        for (name, value) in Processor::current().variables() {
            variables.set(name, value);
        }
        variables
    }

    pub(crate) fn parse(block: &str) -> Self {
        let lines = block.split('\0').filter(|line| !line.is_empty());
        let split = lines.filter_map(|line| {
            let at = line
                .char_indices()
                .skip(1)
                .find(|(_, letter)| *letter == '=')?
                .0;
            Some((line[..at].to_owned(), line[at + 1..].to_owned()))
        });
        Self(split.collect())
    }

    pub(crate) fn choose(&mut self, chosen: &Preferences) {
        for (name, value) in &chosen.variables {
            self.set(name, value.clone());
        }
    }

    pub(crate) fn block(self) -> Vec<u16> {
        let mut block = Vec::new();
        for (name, value) in self.sorted() {
            block.extend(format!("{name}={value}").encode_utf16());
            block.push(0);
        }
        block.push(0);
        block
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(known, _)| known.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    fn set(&mut self, name: &str, value: String) {
        match self
            .0
            .iter_mut()
            .find(|(known, _)| known.eq_ignore_ascii_case(name))
        {
            Some((_, known)) => *known = value,
            None => self.0.push((name.to_owned(), value)),
        }
    }

    fn take(&mut self, key: Option<&Key>) {
        const TEXT: u32 = 1;
        const EXPANDABLE_TEXT: u32 = 2;
        let values = key.map(Key::values).unwrap_or_default();
        let has_path = self.get("Path").is_some();
        for kind in [TEXT, EXPANDABLE_TEXT] {
            for value in values.iter().filter(|value| value.kind == kind) {
                let Ok(text) = from_utf16_bytes(&value.data) else {
                    continue;
                };
                let text = text.trim_end_matches('\0');
                let text = if kind == EXPANDABLE_TEXT {
                    self.expanded(text)
                } else {
                    text.to_owned()
                };
                let first = self.get("Path").unwrap_or_default().trim_end_matches(';');
                let text = if value.name.eq_ignore_ascii_case("Path") && has_path {
                    format!("{first};{text}")
                } else {
                    text
                };
                self.set(&value.name, text);
            }
        }
    }

    fn expanded(&self, text: &str) -> String {
        let mut expanded = String::with_capacity(text.len());
        let mut rest = text;
        while let Some((before, after)) = rest.split_once('%') {
            expanded.push_str(before);
            let found = after
                .split_once('%')
                .and_then(|(name, after)| Some((self.get(name)?, after)));
            match found {
                Some((value, after)) => {
                    expanded.push_str(value);
                    rest = after;
                }
                None => {
                    expanded.push('%');
                    rest = after;
                }
            }
        }
        expanded.push_str(rest);
        expanded
    }

    pub(crate) fn sorted(mut self) -> Vec<(String, String)> {
        self.0.sort_by_key(|(name, _)| name.to_uppercase());
        self.0
    }
}
