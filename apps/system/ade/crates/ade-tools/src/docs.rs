use std::collections::BTreeMap;
use std::sync::OnceLock;

use rikka_prompt::{Facts, Prompt};

use crate::error::{Error, Result};
use crate::naming::Naming;

pub const ASK: &str = "ask";
pub const BASH: &str = "bash";
pub const COMPUTER: &str = "computer";
pub(crate) const DEFERRED: &str = "deferred";
pub const EDIT: &str = "edit";
pub const JOB: &str = "job";
pub const SECRET: &str = "secret";
pub const TOOL_SEARCH: &str = "tool_search";
pub(crate) const TOOL_SEARCH_SERVERS: &str = "tool_search_servers";
pub const VIEW: &str = "view";
pub const WEB_FETCH: &str = "web_fetch";
pub const WEB_SEARCH: &str = "web_search";
pub const WRITE: &str = "write";

const UNLISTED: [&str; 2] = [DEFERRED, TOOL_SEARCH_SERVERS];

const DOCUMENTS: [(&str, &str); 13] = [
    (ASK, include_str!("../../../prompts/tools/ask.md")),
    (BASH, include_str!("../../../prompts/tools/bash.md")),
    (COMPUTER, include_str!("../../../prompts/tools/computer.md")),
    (DEFERRED, include_str!("../../../prompts/deferred.md")),
    (EDIT, include_str!("../../../prompts/tools/edit.md")),
    (JOB, include_str!("../../../prompts/tools/job.md")),
    (SECRET, include_str!("../../../prompts/tools/secret.md")),
    (
        TOOL_SEARCH,
        include_str!("../../../prompts/tools/tool_search.md"),
    ),
    (
        TOOL_SEARCH_SERVERS,
        include_str!("../../../prompts/tools/tool_search_servers.md"),
    ),
    (VIEW, include_str!("../../../prompts/tools/view.md")),
    (
        WEB_FETCH,
        include_str!("../../../prompts/tools/web_fetch.md"),
    ),
    (
        WEB_SEARCH,
        include_str!("../../../prompts/tools/web_search.md"),
    ),
    (WRITE, include_str!("../../../prompts/tools/write.md")),
];

#[derive(Clone, Debug)]
pub(crate) struct Docs {
    prompts: BTreeMap<&'static str, Prompt>,
}

impl Docs {
    pub(crate) fn load() -> rikka_prompt::Result<Docs> {
        let mut prompts = BTreeMap::new();
        for (stem, text) in DOCUMENTS {
            prompts.insert(stem, Prompt::read(stem, text)?);
        }
        Ok(Docs { prompts })
    }

    pub(crate) fn get(&self, stem: &str) -> Result<&Prompt> {
        self.prompts
            .get(stem)
            .ok_or_else(|| Error::UnknownDocument(stem.to_owned()))
    }

    pub(crate) fn facts(&self) -> Facts {
        let mut facts = Facts::new();
        for (stem, prompt) in self.named() {
            facts.set(format!("{stem}_tool"), prompt.name());
        }
        facts
    }

    fn naming(&self) -> Naming {
        Naming::from_names(
            self.named()
                .map(|(stem, prompt)| (stem, prompt.name().to_owned())),
        )
    }

    pub(crate) fn deferred(&self) -> Vec<&str> {
        self.named()
            .filter(|(stem, prompt)| *stem != TOOL_SEARCH && prompt.is_deferred())
            .map(|(_, prompt)| prompt.name())
            .collect()
    }

    fn named(&self) -> impl Iterator<Item = (&'static str, &Prompt)> {
        self.prompts
            .iter()
            .filter(|(stem, _)| !UNLISTED.contains(*stem))
            .map(|(stem, prompt)| (*stem, prompt))
    }
}

pub fn facts() -> rikka_prompt::Result<Facts> {
    Ok(Docs::load()?.facts())
}

#[must_use]
pub fn naming() -> &'static Naming {
    static NAMING: OnceLock<Naming> = OnceLock::new();
    NAMING.get_or_init(|| Docs::load().map(|docs| docs.naming()).unwrap_or_default())
}
