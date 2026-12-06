use std::collections::BTreeMap;

use rikka_backup::Configured;
use rikka_nix_edit::{AttrPath, Document, Entry, Expr, Set};
use rikka_nixos_layout::input::{ADDONS_OPTION, StartupKeyboard};
use rikka_nixos_layout::{Module, Packages};

use crate::{
    answers::Answers,
    error::{Error, Result},
    keyboard::Keyboard,
    locale::LOCALES,
    rikka::{ENGINE, LAYOUT, SOURCES, VARIANT},
};

const OVERLAID: [Module; 4] = [Module::Apps, Module::Ime, Module::Nix, Module::System];
const ENGLISH_MESSAGES: &str = "en_US.UTF-8";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Start {
    #[default]
    Fresh,
    Backup,
    Repository,
}

impl Start {
    pub const ALL: &'static [Start] = &[Start::Fresh, Start::Backup, Start::Repository];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Fresh => "A fresh install",
            Self::Backup => "A Rikka backup file",
            Self::Repository => "A configuration repository (Git)",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Restored {
    pub modules: Vec<Configured>,
    pub declared_for: Option<String>,
    pub pending: Option<String>,
    pub sign_ins: usize,
    pub preferences: usize,
}

impl Restored {
    pub fn prefill(&self, answers: &mut Answers) -> Result<()> {
        let documents: BTreeMap<Module, Document> = self
            .modules
            .iter()
            .map(|configured| {
                Document::parse(configured.text.clone())
                    .map(|document| (configured.module, document))
            })
            .collect::<rikka_nix_edit::Result<_>>()?;
        if let Some(system) = documents.get(&Module::System) {
            if let Some(hostname) = system.get::<String>("networking.hostName")? {
                answers.hostname = hostname;
            }
            if let Some(zone) = system.get::<String>("time.timeZone")? {
                answers.timezone = zone;
            }
            if let Some(name) = system.get::<String>("i18n.defaultLocale")?
                && let Some(locale) = LOCALES.iter().find(|locale| locale.name == name)
            {
                answers.locale = locale;
            }
            answers.english_messages = system
                .get::<String>("i18n.extraLocaleSettings.LC_MESSAGES")?
                .is_some_and(|messages| messages == ENGLISH_MESSAGES);
            if let Some(keyboard) = StartupKeyboard::read(system)?
                .and_then(|startup| Keyboard::named(&startup.layout, &startup.variant))
            {
                answers.keyboard = keyboard;
            }
        }
        if let Some(ime) = documents.get(&Module::Ime) {
            if let Some(keyboard) = typed_keyboard(ime)? {
                answers.keyboard = keyboard;
            }
            answers.addons = ime
                .get::<Packages>(ADDONS_OPTION)?
                .map(|packages| packages.names().collect())
                .unwrap_or_default();
        }
        if let Some(nix) = documents.get(&Module::Nix)
            && let Some(unfree) = nix.get::<bool>("nixpkgs.config.allowUnfree")?
        {
            answers.allow_unfree = unfree;
        }
        if let Some(apps) = documents.get(&Module::Apps) {
            let ids: Vec<String> = answers
                .catalog
                .optional()
                .map(|component| component.id.clone())
                .collect();
            for id in ids {
                let enabled = apps.get::<bool>(["rikka", "apps", id.as_str(), "enable"])?;
                answers.choose_app(&id, enabled.unwrap_or(false));
            }
        }
        if answers.username.is_empty()
            && let Some(user) = &self.declared_for
        {
            answers.username.clone_from(user);
        }
        Ok(())
    }

    pub fn render(
        &self,
        module: Module,
        generated: &Set,
        answers: &Answers,
    ) -> Result<Option<String>> {
        let Some(configured) = self
            .modules
            .iter()
            .find(|configured| configured.module == module)
        else {
            return Ok(None);
        };
        let mut documents = Configured::documents(
            std::slice::from_ref(configured),
            self.declared_for.as_deref(),
            &answers.username,
        )
        .map_err(|error| Error::Restore(error.to_string()))?;
        let Some(mut document) = documents.remove(&module) else {
            return Ok(None);
        };
        if OVERLAID.contains(&module) {
            if module == Module::Ime {
                document.remove(ADDONS_OPTION)?;
            }
            for entry in generated.entries() {
                if let Entry::Binding { path, value } = entry {
                    document.set(path, value.clone())?;
                }
            }
            if module == Module::System {
                answers.keyboard.startup().write(&mut document)?;
            }
        }
        Ok(Some(document.to_string()))
    }
}

fn typed_keyboard(ime: &Document) -> Result<Option<&'static Keyboard>> {
    let sources = ime.get::<Vec<Set>>(SOURCES)?.unwrap_or_default();
    let layout = AttrPath::new([LAYOUT])?;
    let variant = AttrPath::new([VARIANT])?;
    let engine = AttrPath::new([ENGINE])?;
    Ok(sources
        .iter()
        .rev()
        .filter(|source| source.get(&engine).is_none())
        .find_map(|source| {
            Keyboard::named(
                source.get(&layout)?.as_str()?,
                source
                    .get(&variant)
                    .and_then(Expr::as_str)
                    .unwrap_or_default(),
            )
        }))
}
