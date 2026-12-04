use std::path::{Path, PathBuf};

use ade_scope::{Diagnostic, Scope};
use rikka_app::prelude::*;
use rikka_widgets::column;

use crate::notice::notice;
use crate::settings::diagnostic::diagnostics_notice;
use crate::settings::rows::{Located, located};
use crate::settings::scope::whose;

pub(crate) trait Catalog: Default {
    type Entry;

    fn folder(scope: Scope, project: Option<&Path>) -> Option<PathBuf>;

    fn find(project: Option<&Path>) -> Self;

    fn entries(&self) -> &[Self::Entry];

    fn diagnostics(&self) -> &[Diagnostic];

    fn card(entry: &Self::Entry) -> impl View;
}

pub(crate) struct Labels {
    pub(crate) trouble: Label,
    pub(crate) projectless: Label,
    pub(crate) folders: Label,
    pub(crate) found: Label,
    pub(crate) none: Label,
}

#[derive(Debug, Default)]
pub(crate) struct Listing<C> {
    folders: Vec<Located>,
    catalog: C,
}

impl<C: Catalog> Listing<C> {
    pub(crate) fn reread(&mut self, root: Option<PathBuf>) {
        let root = root.as_deref();
        self.folders = Scope::PARTICULAR_FIRST
            .map(|scope| Located::find(scope, C::folder(scope, root)))
            .to_vec();
        self.catalog = C::find(root);
    }
}

pub(crate) fn view<C: Catalog>(listing: &Listing<C>, labels: Labels) -> impl View {
    column! {
        folders(&listing.folders, labels.folders, labels.projectless);
        entries(&listing.catalog, labels.found, labels.none);
        diagnostics_notice(labels.trouble, listing.catalog.diagnostics());
    }
    .gap(Space::NORMAL)
    .fill_width()
}

fn folders(folders: &[Located], title: Label, projectless: Label) -> impl View {
    let rows = column! {
        for folder in folders {
            match folder.path() {
                Some(at) => located(
                    MaterialSymbol::FOLDER_OPEN,
                    MaterialSymbol::FOLDER_OFF,
                    text(whose(folder.scope)).caption(),
                    at,
                    folder.is_present(),
                )
                .any(),
                None => notice(
                    MaterialSymbol::INFO,
                    projectless.clone(),
                    palette().text_muted,
                )
                .any(),
            }
        }
    }
    .gap(Space::TIGHT)
    .fill_width();

    section(title, rows)
}

fn entries<C: Catalog>(catalog: &C, title: Label, none: Label) -> Container {
    if catalog.entries().is_empty() {
        return section(title, text(none).caption().muted());
    }

    let rows = column! {
        for (nth, entry) in catalog.entries().iter().enumerate() {
            if nth > 0 {
                rule();
            }
            C::card(entry);
        }
    }
    .gap(Space::TIGHT)
    .fill_width();

    section(title, rows)
}
