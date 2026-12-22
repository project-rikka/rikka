use rikka_types::Choice;

use crate::key::Key;
use crate::schema::Schema;

pub const DOMAIN: &str = "rikka.emoji";

pub const TYPE: &str = "type";
pub const SKIN_TONE: &str = "skin-tone";

pub const TYPE_DEFAULT: bool = true;

#[must_use]
pub fn schema<Tone: Choice>() -> Schema {
    Schema::new(DOMAIN)
        .summary("Emoji picker")
        .key(Key::bool(TYPE, TYPE_DEFAULT).summary(
            "Whether choosing an emoji types it into the focused window; otherwise it is copied to the clipboard",
        ))
        .key(
            Key::choice::<Tone>(SKIN_TONE)
                .summary("Skin tone for emoji that support it"),
        )
}
