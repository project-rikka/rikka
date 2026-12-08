use browser_devtools_ui::{Panel, Placement, Preferences as DevTools};
use rikka_settings::{Key, Schema};

use crate::{Preferences, replace};

const PLACEMENT: &str = "devtools-placement";
const PANEL: &str = "devtools-panel";
const SIZE: &str = "devtools-size";
const SPLIT_CONSOLE: &str = "devtools-split-console";
const PERSIST_LOGS: &str = "devtools-persist-logs";
const DISABLE_CACHE: &str = "devtools-disable-cache";
const TIMESTAMPS: &str = "devtools-timestamps";
const INDENT: &str = "devtools-indent";
const INDENTS: [i64; 3] = [2, 4, 8];
const DEFAULT_INDENT: u32 = 2;
const PERCENT: f32 = 100.0;

impl Preferences {
    pub fn devtools(&self) -> DevTools {
        self.observers.read();
        let settings = self.settings.borrow();
        let size: i64 = settings.get(SIZE);
        let indent: i64 = settings.get(INDENT);
        DevTools {
            placement: settings.choice(PLACEMENT),
            panel: settings.choice(PANEL),
            size: size as f32 / PERCENT,
            split_console: settings.get(SPLIT_CONSOLE),
            persist_logs: settings.get(PERSIST_LOGS),
            disable_cache: settings.get(DISABLE_CACHE),
            timestamps: settings.get(TIMESTAMPS),
            indent: u32::try_from(indent).unwrap_or(DEFAULT_INDENT),
        }
    }

    pub fn set_devtools(&self, devtools: DevTools) {
        self.write(|settings| {
            let changes = [
                settings.set_choice(PLACEMENT, devtools.placement),
                settings.set_choice(PANEL, devtools.panel),
                replace(settings, SIZE, (devtools.size * PERCENT).round() as i64),
                replace(settings, SPLIT_CONSOLE, devtools.split_console),
                replace(settings, PERSIST_LOGS, devtools.persist_logs),
                replace(settings, DISABLE_CACHE, devtools.disable_cache),
                replace(settings, TIMESTAMPS, devtools.timestamps),
                replace(settings, INDENT, i64::from(devtools.indent)),
            ];
            changes.contains(&true)
        });
    }
}

pub(super) fn keys(schema: Schema) -> Schema {
    schema
        .key(Key::choice::<Placement>(PLACEMENT).summary("Where the developer tools open"))
        .key(Key::choice::<Panel>(PANEL).summary("Developer tool shown when the toolbox opens"))
        .key(
            Key::int(SIZE, 40)
                .range(10..=90)
                .summary("Docked developer tools size in percent of the page"),
        )
        .key(
            Key::bool(SPLIT_CONSOLE, false).summary("Show the console below other developer tools"),
        )
        .key(
            Key::bool(PERSIST_LOGS, false)
                .summary("Keep console and network logs across navigations"),
        )
        .key(
            Key::bool(DISABLE_CACHE, true)
                .summary("Disable the HTTP cache while the developer tools are open"),
        )
        .key(Key::bool(TIMESTAMPS, false).summary("Show timestamps in the console"))
        .key(
            Key::int(INDENT, i64::from(DEFAULT_INDENT))
                .choices(INDENTS)
                .summary("Indent size of the developer tools editors"),
        )
}
