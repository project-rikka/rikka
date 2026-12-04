mod card;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ade_command::{Command, Commands};
use ade_scope::{Diagnostic, Scope};
use rikka_app::prelude::*;

use crate::settings::catalog::{self, Catalog, Labels, Listing};

impl Catalog for Commands {
    type Entry = Arc<Command>;

    fn folder(scope: Scope, project: Option<&Path>) -> Option<PathBuf> {
        Commands::folder(scope, project)
    }

    fn find(project: Option<&Path>) -> Self {
        Commands::find(project)
    }

    fn entries(&self) -> &[Arc<Command>] {
        self.all()
    }

    fn diagnostics(&self) -> &[Diagnostic] {
        Commands::diagnostics(self)
    }

    fn card(entry: &Arc<Command>) -> impl View {
        card::card(entry)
    }
}

pub(crate) fn view(commands: &Listing<Commands>) -> impl View {
    catalog::view(
        commands,
        Labels {
            trouble: tr!("ade.settings.commands.trouble"),
            projectless: tr!("ade.settings.commands.projectless"),
            folders: tr!("ade.settings.commands.folders"),
            found: tr!("ade.settings.commands.found"),
            none: tr!("ade.settings.commands.none"),
        },
    )
}
