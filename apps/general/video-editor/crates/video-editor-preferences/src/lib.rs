mod export;
mod timeline;

use rikka_settings::{Key, Schema};

pub use timeline::Display;

const DOMAIN: &str = "rikka.video-editor";

#[derive(Debug)]
pub struct Preferences(rikka_settings::seam::Preferences);

impl Preferences {
    #[must_use]
    pub fn open() -> Preferences {
        Preferences(rikka_settings::seam::Preferences::open(Self::schema()))
    }

    #[must_use]
    pub fn schema() -> Schema {
        let schema = Schema::new(DOMAIN).summary("Video Editor");
        timeline::keys(export::keys(schema))
    }
}

fn choice<T: Copy + PartialEq>(name: &str, table: &[(T, &'static str)], default: T) -> Key {
    named_choice(
        name,
        table.iter().map(|(_, name)| *name),
        name_of(table, default),
    )
}

fn named_choice<'a>(name: &str, names: impl IntoIterator<Item = &'a str>, default: &str) -> Key {
    Key::string(name, default).choices(names.into_iter().map(str::to_owned))
}

fn named<T: Copy>(table: &[(T, &str)], name: &str) -> Option<T> {
    table
        .iter()
        .find(|(_, candidate)| *candidate == name)
        .map(|(value, _)| *value)
}

fn name_of<T: Copy + PartialEq>(table: &[(T, &'static str)], value: T) -> &'static str {
    table
        .iter()
        .find(|(candidate, _)| *candidate == value)
        .map_or(table[0].1, |(_, name)| name)
}
