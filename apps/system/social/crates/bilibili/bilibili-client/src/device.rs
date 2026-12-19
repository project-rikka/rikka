use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use bilibili_api::sign::WbiKeys;
use rikka_file_format::JsonFormat;
use rikka_sync::Mutex;
use serde::{Deserialize, Serialize};

const FORMAT: JsonFormat = JsonFormat::new("rikka-bilibili-device");
const FILE: &str = "device.json";
pub(crate) const DEVICE_COOKIES: [&str; 7] = [
    "buvid3",
    "buvid4",
    "b_nut",
    "_uuid",
    "buvid_fp",
    "bili_ticket",
    "bili_ticket_expires",
];
const DAY: u64 = 24 * 60 * 60;
const CHINA_OFFSET: u64 = 8 * 60 * 60;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct State {
    cookies: BTreeMap<String, String>,
    activated: bool,
    ticket_until: u64,
    wbi: Option<WbiKeys>,
    wbi_day: u64,
}

#[derive(Debug)]
pub(crate) struct Device {
    file: PathBuf,
    state: Mutex<State>,
    pub(crate) setup: tokio::sync::Mutex<()>,
    pub(crate) attempted: std::sync::atomic::AtomicU64,
}

pub(crate) fn day_of(now: u64) -> u64 {
    (now + CHINA_OFFSET) / DAY
}

impl Device {
    pub(crate) fn open(folder: &Path) -> Device {
        let file = folder.join(FILE);
        let state = match FORMAT.load(&file) {
            Ok(state) => state,
            Err(rikka_file_format::Error::Read { source, .. })
                if source.kind() == std::io::ErrorKind::NotFound =>
            {
                State::default()
            }
            Err(error) => {
                tracing::warn!("bilibili device identity unreadable, making a new one: {error}");
                State::default()
            }
        };
        Device {
            file,
            state: Mutex::new(state),
            setup: tokio::sync::Mutex::new(()),
            attempted: std::sync::atomic::AtomicU64::new(0),
        }
    }

    fn save(&self, state: &State) {
        if let Err(error) = FORMAT.save(&self.file, state) {
            tracing::warn!("failed to save the bilibili device identity: {error}");
        }
    }

    fn change(&self, change: impl FnOnce(&mut State)) {
        let mut state = self.state.lock();
        let before = state.clone();
        change(&mut state);
        if *state != before {
            self.save(&state);
        }
    }

    pub(crate) fn cookies(&self) -> BTreeMap<String, String> {
        self.state.lock().cookies.clone()
    }

    pub(crate) fn cookie(&self, name: &str) -> Option<String> {
        self.state.lock().cookies.get(name).cloned()
    }

    pub(crate) fn set_cookies(&self, cookies: impl IntoIterator<Item = (String, String)>) {
        self.change(|state| state.cookies.extend(cookies));
    }

    pub(crate) fn is_activated(&self) -> bool {
        self.state.lock().activated
    }

    pub(crate) fn mark_activated(&self) {
        self.change(|state| state.activated = true);
    }

    pub(crate) fn ticket_until(&self) -> u64 {
        self.state.lock().ticket_until
    }

    pub(crate) fn set_ticket(&self, ticket: String, until: u64) {
        self.change(|state| {
            state.cookies.insert("bili_ticket".to_owned(), ticket);
            state
                .cookies
                .insert("bili_ticket_expires".to_owned(), until.to_string());
            state.ticket_until = until;
        });
    }

    pub(crate) fn wbi(&self, now: u64) -> Option<WbiKeys> {
        let state = self.state.lock();
        state.wbi.clone().filter(|_| state.wbi_day == day_of(now))
    }

    pub(crate) fn set_wbi(&self, keys: WbiKeys, now: u64) {
        self.change(|state| {
            state.wbi = Some(keys);
            state.wbi_day = day_of(now);
        });
    }

    pub(crate) fn forget_wbi(&self) {
        self.change(|state| state.wbi = None);
    }
}
