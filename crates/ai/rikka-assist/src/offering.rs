use std::collections::BTreeMap;

use rikka_mcp::protocol::Implementation;

use crate::effect::Effect;
use crate::error::{Error, Result};
use crate::guide::{Chapter, Handbook};

const LONGEST: usize = 24;

#[derive(Clone, Debug)]
pub struct Offering {
    kit: String,
    title: String,
    about: String,
    instructions: String,
    gists: BTreeMap<String, Vec<String>>,
    effects: BTreeMap<String, Effect>,
    handbook: Handbook,
}

fn is_kit(name: &str) -> bool {
    name.chars()
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic())
        && name.len() <= LONGEST
        && name.chars().all(|letter| letter.is_ascii_alphanumeric())
}

impl Offering {
    pub fn new(kit: impl Into<String>) -> Result<Offering> {
        let kit = kit.into();
        if !is_kit(&kit) {
            return Err(Error::Unnamable(kit));
        }
        Ok(Offering {
            title: kit.clone(),
            kit,
            about: String::new(),
            instructions: String::new(),
            gists: BTreeMap::new(),
            effects: BTreeMap::new(),
            handbook: Handbook::default(),
        })
    }

    #[must_use]
    pub fn with_title(mut self, title: impl Into<String>) -> Offering {
        self.title = title.into();
        self
    }

    #[must_use]
    pub fn with_description(mut self, about: impl Into<String>) -> Offering {
        self.about = about.into();
        self
    }

    #[must_use]
    pub fn with_instructions(mut self, instructions: impl Into<String>) -> Offering {
        self.instructions = instructions.into();
        self
    }

    #[must_use]
    pub fn gist<S: Into<String>>(
        mut self,
        tool: impl Into<String>,
        paths: impl IntoIterator<Item = S>,
    ) -> Offering {
        self.gists
            .insert(tool.into(), paths.into_iter().map(Into::into).collect());
        self
    }

    #[must_use]
    pub fn effect(mut self, tool: impl Into<String>, effect: Effect) -> Offering {
        self.effects.insert(tool.into(), effect);
        self
    }

    pub(crate) fn guided(mut self, chapters: &[Chapter]) -> Offering {
        self.handbook = Handbook::new(chapters);
        self
    }

    pub(crate) fn handbook(&self) -> &Handbook {
        &self.handbook
    }

    #[must_use]
    pub fn kit(&self) -> &str {
        &self.kit
    }

    pub(crate) fn instructions(&self) -> &str {
        &self.instructions
    }

    pub(crate) fn gist_of(&self, tool: &str) -> &[String] {
        self.gists.get(tool).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn effect_of(&self, tool: &str) -> Option<Effect> {
        self.effects.get(tool).copied()
    }

    pub(crate) fn implementation(&self) -> Implementation {
        let implementation =
            Implementation::new(&self.kit, env!("CARGO_PKG_VERSION")).with_title(&self.title);
        match self.about.is_empty() {
            true => implementation,
            false => implementation.with_description(&self.about),
        }
    }
}
