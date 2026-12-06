use rikka_ime::InputSource;
use rikka_nix::input::{StartupKeyboard, is_latin};
use rikka_nix::{Document, Module};

use crate::pending::Pending;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Startup {
    Unknown,
    Applied,
    AfterApply,
}

pub(crate) fn follow(sources: &[InputSource], pending: &mut Pending) {
    let wanted = keyboard(sources);
    let Some(system) = pending.edited(Module::System) else {
        return;
    };
    if wanted.is_declared_in(system).unwrap_or(true) {
        return;
    }
    pending.change(Module::System, |document| Ok(wanted.write(document)?));
}

pub(crate) fn state(sources: &[InputSource], pending: &Pending) -> Startup {
    let wanted = keyboard(sources);
    let declares = |document: Option<&Document>| {
        document.is_some_and(|document| wanted.is_declared_in(document).unwrap_or(false))
    };
    match (
        declares(pending.saved(Module::System)),
        declares(pending.edited(Module::System)),
    ) {
        (true, true) => Startup::Applied,
        (false, true) => Startup::AfterApply,
        (_, false) => Startup::Unknown,
    }
}

pub(crate) fn row(sources: &[InputSource]) -> Option<usize> {
    sources
        .iter()
        .position(|source| is_latin(&source.layout, &source.variant))
}

fn keyboard(sources: &[InputSource]) -> StartupKeyboard {
    StartupKeyboard::first_latin(
        sources
            .iter()
            .map(|source| (source.layout.as_str(), source.variant.as_str())),
    )
}
