use rikka_languages::Language;
use rikka_types::Choice;
use serde_json::{Value, json};

use crate::code_mode::CodeMode;
use crate::display::Display;
use crate::message::Watch;
use crate::script::TRANSLATOR_SCRIPT;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Translate {
        session: u64,
        to: Language,
        display: Display,
        code: CodeMode,
    },
    Restore,
}

impl Command {
    /// The answer to a frame as a script expression, with the translator in it for a frame that needs it.
    #[must_use]
    pub fn answer(&self, frame: &Watch) -> String {
        let command = self.to_json();
        match self.brings_translator(frame) {
            true => format!("{{...{command}, translator: ({TRANSLATOR_SCRIPT})}}"),
            false => command.to_string(),
        }
    }

    #[must_use]
    pub fn brings_translator(&self, frame: &Watch) -> bool {
        matches!(self, Command::Translate { .. }) && !frame.translator
    }

    fn to_json(&self) -> Value {
        match self {
            Command::Translate {
                session,
                to,
                display,
                code,
            } => json!({
                "do": "translate",
                "session": session,
                "to": to.tag(),
                "display": display.slug(),
                "code": code.slug(),
            }),
            Command::Restore => json!({ "do": "restore" }),
        }
    }
}
