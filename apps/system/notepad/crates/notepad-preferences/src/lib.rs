use futures_util::Stream;
use rikka_settings::seam::Announcement;
use rikka_settings::{Key, Schema};
use rikka_types::Choice;

const DOMAIN: &str = "rikka.notepad";
const WORD_WRAP: &str = "word-wrap";
const LINE_NUMBERS: &str = "line-numbers";
const FONT: &str = "font";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Font {
    #[default]
    Monospace,
    Proportional,
}

impl Choice for Font {
    const ALL: &'static [Font] = &[Font::Monospace, Font::Proportional];

    fn slug(self) -> &'static str {
        match self {
            Font::Monospace => "monospace",
            Font::Proportional => "proportional",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Presentation {
    pub word_wrap: bool,
    pub line_numbers: bool,
    pub font: Font,
}

#[derive(Debug)]
pub struct Preferences(rikka_settings::seam::Preferences);

impl Preferences {
    #[must_use]
    pub fn open() -> Preferences {
        Preferences(rikka_settings::seam::Preferences::open(Self::schema()))
    }

    #[must_use]
    pub fn schema() -> Schema {
        Schema::new(DOMAIN)
            .summary("Notepad")
            .key(Key::bool(WORD_WRAP, true).summary("Wrap long lines at the window edge"))
            .key(Key::bool(LINE_NUMBERS, false).summary("Show line numbers beside the text"))
            .key(Key::choice::<Font>(FONT).summary("Typeface of the text"))
    }

    #[must_use]
    pub fn presentation(&self) -> Presentation {
        Presentation {
            word_wrap: self.0.get(WORD_WRAP),
            line_numbers: self.0.get(LINE_NUMBERS),
            font: self.0.choice(FONT),
        }
    }

    pub fn set_word_wrap(&mut self, word_wrap: bool) {
        self.0.set(WORD_WRAP, word_wrap);
    }

    pub fn set_line_numbers(&mut self, line_numbers: bool) {
        self.0.set(LINE_NUMBERS, line_numbers);
    }

    pub fn set_font(&mut self, font: Font) {
        self.0.set_choice(FONT, font);
    }

    #[must_use]
    pub fn changes(&self) -> Option<impl Stream<Item = Announcement> + Send + 'static> {
        self.0.changes()
    }

    pub fn apply(&mut self, announcement: &Announcement) -> bool {
        match announcement {
            Announcement::Changed(changed) => self.0.apply_change(changed),
            Announcement::Lagged => {
                self.0.refresh();
                true
            }
        }
    }
}
