use std::ops::RangeInclusive;
use std::rc::Rc;

use futures_util::Stream;
use rikka_settings::seam::{Announcement, Preferences};
use rikka_settings::{Key, Schema};
use rikka_types::Choice;

use crate::clipboard::{ClipboardAccess, LIMIT};
use crate::font::Font;
use crate::options::{self, Options};

const DOMAIN: &str = "rikka.terminal";

const FONT_FAMILY: &str = "font-family";
const FONT_SIZE: &str = "font-size";
const SCROLLBACK: &str = "scrollback";
const CLIPBOARD_READ: &str = "clipboard-read";
const CLIPBOARD_WRITE: &str = "clipboard-write";
const CLIPBOARD_LIMIT: &str = "clipboard-max-size";
const TAB_BAR: &str = "tab-bar";
const TITLE_BAR: &str = "title-bar";

const DEFAULT_SIZE: i64 = 13;
const DEFAULT_SCROLLBACK: i64 = options::SCROLLBACK as i64;
const MEBIBYTE: usize = 1 << 20;
const DEFAULT_LIMIT: i64 = (LIMIT / MEBIBYTE) as i64;
const LIMIT_RANGE: RangeInclusive<i64> = 0..=1024;
const ALLOWED: bool = true;
const SHOWN: bool = true;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TabBar {
    #[default]
    Always,
    WithSeveral,
    Never,
}

impl Choice for TabBar {
    const ALL: &'static [TabBar] = &[TabBar::Always, TabBar::WithSeveral, TabBar::Never];

    fn slug(self) -> &'static str {
        match self {
            TabBar::Always => "always",
            TabBar::WithSeveral => "with-several",
            TabBar::Never => "never",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Values {
    family: Rc<str>,
    size: f32,
    scrollback: usize,
    access: ClipboardAccess,
    tab_bar: TabBar,
    title_bar: bool,
}

impl Values {
    fn read(preferences: &Preferences) -> Self {
        Self {
            family: Rc::from(preferences.get::<String>(FONT_FAMILY)),
            size: preferences.get::<i64>(FONT_SIZE) as f32,
            scrollback: preferences.get::<i64>(SCROLLBACK).max(0) as usize,
            access: access(preferences),
            tab_bar: preferences.choice(TAB_BAR),
            title_bar: preferences.get(TITLE_BAR),
        }
    }
}

#[derive(Debug)]
pub struct Config {
    preferences: Preferences,
    values: Values,
    unsaved: bool,
}

impl Config {
    pub const DEFAULT_FONT_FAMILY: &'static str = "monospace";

    pub const FONT_SIZES: RangeInclusive<i64> = 6..=48;

    pub fn load() -> Self {
        let preferences = Preferences::open(Self::schema());
        Self {
            values: Values::read(&preferences),
            preferences,
            unsaved: false,
        }
    }

    pub fn font(&self) -> Font {
        Font::new(&self.values.family, self.values.size)
    }

    pub fn font_family(&self) -> &str {
        &self.values.family
    }

    pub fn font_size(&self) -> f32 {
        self.values.size
    }

    pub fn tab_bar(&self) -> TabBar {
        self.values.tab_bar
    }

    pub fn title_bar(&self) -> bool {
        self.values.title_bar
    }

    pub fn options(&self) -> Options {
        Options::new()
            .scrollback(self.values.scrollback)
            .clipboard(self.values.access)
    }

    pub fn resize_font(&mut self, steps: i32) {
        let size = (self.values.size as i64 + i64::from(steps))
            .clamp(*Self::FONT_SIZES.start(), *Self::FONT_SIZES.end());
        self.set_size(size);
    }

    pub fn reset_font(&mut self) {
        self.set_size(DEFAULT_SIZE);
    }

    pub fn save_font_size(&mut self) {
        if !self.unsaved {
            return;
        }
        self.unsaved = !self.preferences.set(FONT_SIZE, self.values.size as i64);
    }

    pub fn set_font_family(&mut self, family: &str) {
        if *self.values.family == *family {
            return;
        }
        self.values.family = Rc::from(family);
        self.preferences.set(FONT_FAMILY, family);
    }

    pub fn set_font_size(&mut self, size: i64) {
        self.set_size(size.clamp(*Self::FONT_SIZES.start(), *Self::FONT_SIZES.end()));
        self.save_font_size();
    }

    pub fn set_tab_bar(&mut self, tab_bar: TabBar) {
        if self.values.tab_bar == tab_bar {
            return;
        }
        self.values.tab_bar = tab_bar;
        self.preferences.set_choice(TAB_BAR, tab_bar);
    }

    pub fn set_title_bar(&mut self, shown: bool) {
        if self.values.title_bar == shown {
            return;
        }
        self.values.title_bar = shown;
        self.preferences.set(TITLE_BAR, shown);
    }

    pub fn changes(&self) -> Option<impl Stream<Item = Announcement> + Send + 'static> {
        self.preferences.changes()
    }

    pub fn apply(&mut self, announcement: &Announcement) -> bool {
        match announcement {
            Announcement::Changed(changed) => {
                if !self.preferences.apply_change(changed) {
                    return false;
                }
            }
            Announcement::Lagged => self.preferences.refresh(),
        }
        let mut read = Values::read(&self.preferences);
        if self.unsaved {
            read.size = self.values.size;
        }
        if read == self.values {
            return false;
        }
        self.values = read;
        true
    }

    fn set_size(&mut self, size: i64) {
        if size as f32 == self.values.size {
            return;
        }
        self.values.size = size as f32;
        self.unsaved = true;
    }
}

impl Config {
    #[must_use]
    pub fn schema() -> Schema {
        Schema::new(DOMAIN)
            .summary("Terminal")
            .key(
                Key::string(FONT_FAMILY, Self::DEFAULT_FONT_FAMILY)
                    .summary("The fixed-pitch family the grid is drawn in"),
            )
            .key(
                Key::int(FONT_SIZE, DEFAULT_SIZE)
                    .range(Self::FONT_SIZES)
                    .summary("How big the text is, in logical pixels"),
            )
            .key(
                Key::int(SCROLLBACK, DEFAULT_SCROLLBACK)
                    .range(0..=1_000_000)
                    .summary("How many lines that have scrolled off the top are kept"),
            )
            .key(
                Key::bool(CLIPBOARD_READ, false)
                    .summary("Whether a program may read what the selections hold"),
            )
            .key(
                Key::bool(CLIPBOARD_WRITE, ALLOWED)
                    .summary("Whether a program may put anything on the selections"),
            )
            .key(
                Key::int(CLIPBOARD_LIMIT, DEFAULT_LIMIT)
                    .range(LIMIT_RANGE)
                    .summary(
                        "How much one clipboard sequence may carry, in mebibytes; 0 is any amount",
                    ),
            )
            .key(Key::choice::<TabBar>(TAB_BAR).summary(
                "When each pane shows its tabs: always, only while it holds several, or never",
            ))
            .key(
                Key::bool(TITLE_BAR, SHOWN)
                    .summary("Whether windows draw a title bar; without one, only the grid shows"),
            )
    }
}

fn access(preferences: &Preferences) -> ClipboardAccess {
    let limit = preferences
        .get::<i64>(CLIPBOARD_LIMIT)
        .clamp(0, *LIMIT_RANGE.end());
    ClipboardAccess::new()
        .reading(preferences.get(CLIPBOARD_READ))
        .writing(preferences.get(CLIPBOARD_WRITE))
        .limit((limit > 0).then(|| limit as usize * MEBIBYTE))
}
