mod card;

use std::path::{Path, PathBuf};

use ade_scope::{Diagnostic, Scope};
use ade_skill::{Skill, Skills};
use rikka_app::prelude::*;

use crate::settings::catalog::{self, Catalog, Labels, Listing};

impl Catalog for Skills {
    type Entry = Skill;

    fn folder(scope: Scope, project: Option<&Path>) -> Option<PathBuf> {
        Skills::folder(scope, project)
    }

    fn find(project: Option<&Path>) -> Self {
        Skills::find(project)
    }

    fn entries(&self) -> &[Skill] {
        self.all()
    }

    fn diagnostics(&self) -> &[Diagnostic] {
        Skills::diagnostics(self)
    }

    fn card(entry: &Skill) -> impl View {
        card::card(entry)
    }
}

pub(crate) fn view(skills: &Listing<Skills>) -> impl View {
    catalog::view(
        skills,
        Labels {
            trouble: tr!("ade.settings.skills.trouble"),
            projectless: tr!("ade.settings.skills.projectless"),
            folders: tr!("ade.settings.skills.folders"),
            found: tr!("ade.settings.skills.found"),
            none: tr!("ade.settings.skills.none"),
        },
    )
}
