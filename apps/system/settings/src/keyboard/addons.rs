use rikka_app::prelude::*;
use rikka_ime::InputSource;
use rikka_nix::input::{ADDONS_OPTION, Addon};
use rikka_nix::{Document, Module, Packages};

use crate::pending::{Pending, toggled};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Install {
    Absent,
    Staged,
    Saved,
}

#[derive(Debug)]
pub(crate) struct Installed {
    saved: Vec<String>,
    edited: Option<Vec<String>>,
}

impl Installed {
    pub(crate) fn read(pending: &Pending) -> Self {
        Self {
            saved: listed(pending.saved(Module::Ime)),
            edited: pending
                .edited(Module::Ime)
                .map(|document| listed(Some(document))),
        }
    }

    pub(crate) fn is_managed(&self) -> bool {
        self.edited.is_some()
    }

    pub(crate) fn install(&self, addon: &Addon) -> Install {
        let lists = |packages: &[String]| packages.iter().any(|package| package == addon.package);
        match (
            lists(&self.saved),
            self.edited.as_deref().is_some_and(lists),
        ) {
            (_, false) => Install::Absent,
            (false, true) => Install::Staged,
            (true, true) => Install::Saved,
        }
    }
}

pub(crate) fn label(addon: &Addon) -> Label {
    Label::translated_or(
        &format!("settings.keyboard.package.{}", addon.slug),
        addon.title,
    )
}

pub(crate) fn include(pending: &mut Pending, addon: &Addon) {
    stage(pending, addon, true);
}

pub(crate) fn exclude(pending: &mut Pending, addon: &Addon) {
    stage(pending, addon, false);
}

pub(crate) fn release(pending: &mut Pending, removed: &InputSource, remaining: &[InputSource]) {
    let Some(addon) = Addon::providing(&removed.engine) else {
        return;
    };
    let used = remaining
        .iter()
        .any(|source| Addon::providing(&source.engine) == Some(addon));
    if !used && Installed::read(pending).install(addon) == Install::Staged {
        exclude(pending, addon);
    }
}

fn stage(pending: &mut Pending, addon: &Addon, on: bool) {
    let listed = listed(pending.edited(Module::Ime));
    if listed.iter().any(|package| package == addon.package) == on {
        return;
    }
    let packages = toggled(&listed, addon.package, on);
    match packages.is_empty() {
        true => pending.remove(Module::Ime, ADDONS_OPTION),
        false => pending.set(Module::Ime, ADDONS_OPTION, Packages::new(&packages)),
    }
}

fn listed(document: Option<&Document>) -> Vec<String> {
    document
        .and_then(|document| document.get::<Packages>(ADDONS_OPTION).ok().flatten())
        .map(|packages| packages.names().collect())
        .unwrap_or_default()
}
