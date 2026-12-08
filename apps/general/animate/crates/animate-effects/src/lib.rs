mod build;
mod catalog;
mod chain;
mod edit;
mod error;
mod recipe;
mod stack;

pub use build::{IMAGE, MIX, PRESENCE, REACH, REACHES, new_material};
pub use edit::{add, duplicate, move_before, presence, remove, set_on};
pub use error::{Error, Result};
pub use recipe::{Family, Recipe, Section, control_key, family_key, option_key, recipe, recipes};
pub use stack::{Card, Form, Stack};

pub static CATALOGS: &[(&str, &str)] = rikka_i18n::catalogs!();
