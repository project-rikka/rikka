use std::collections::{BTreeMap, BTreeSet, HashSet};

use serde::Deserialize;

use crate::plan::{Mode, Plan, RequirementKind};

const UNUSED: &str = "unused_crate_dependencies";

#[derive(Debug, Default)]
pub(crate) struct Read {
    pub(crate) shown: String,
    pub(crate) unused: Vec<String>,
}

#[derive(Deserialize)]
struct Diagnostic {
    message: Option<String>,
    rendered: Option<String>,
    code: Option<Code>,
}

#[derive(Deserialize)]
struct Code {
    code: String,
}

pub(crate) fn read(stderr: &str) -> Read {
    let mut read = Read::default();
    for line in stderr.lines() {
        let Ok(diagnostic) = serde_json::from_str::<Diagnostic>(line) else {
            read.shown.push_str(line);
            read.shown.push('\n');
            continue;
        };
        if diagnostic.code.is_some_and(|code| code.code == UNUSED) {
            let name = diagnostic
                .message
                .as_deref()
                .and_then(|message| message.split('`').nth(1));
            read.unused.extend(name.map(str::to_owned));
            continue;
        }
        let is_summary = diagnostic.message.as_deref().is_some_and(|message| {
            message.ends_with("warning emitted") || message.ends_with("warnings emitted")
        });
        if let Some(rendered) = diagnostic.rendered
            && !is_summary
        {
            read.shown.push_str(&rendered);
        }
    }
    read
}

#[derive(Debug, Default)]
pub(crate) struct Unused {
    packages: BTreeMap<usize, Uses>,
}

#[derive(Debug, Default)]
struct Uses {
    offered: [BTreeSet<String>; 2],
    used: [HashSet<String>; 2],
}

impl Unused {
    pub(crate) fn add(&mut self, plan: &Plan, index: usize, unused: &[String]) {
        let unit = &plan.units[index];
        let kind = usize::from(unit.mode == Mode::Test || unit.target.is("bench"));
        let uses = self.packages.entry(plan.placed(index).index).or_default();
        for dependency in &unit.dependencies {
            if !plan.is_linkable(dependency.index) {
                continue;
            }
            let name = &dependency.extern_crate_name;
            uses.offered[kind].insert(name.clone());
            if !unused.contains(name) {
                uses.used[kind].insert(name.clone());
            }
        }
    }

    pub(crate) fn report(&self, plan: &Plan) -> Vec<String> {
        let mut found = Vec::new();
        for (&package, uses) in &self.packages {
            let package = &plan.metadata.packages[package];
            for requirement in &package.dependencies {
                let table = match requirement.kind {
                    None => 0,
                    Some(RequirementKind::Dev) => 1,
                    Some(RequirementKind::Build) => continue,
                };
                let name = requirement
                    .rename
                    .as_deref()
                    .unwrap_or(&requirement.name)
                    .replace('-', "_");
                if uses.offered[table].contains(&name) && !uses.used[table].contains(&name) {
                    let section = match (table, uses.used[1].contains(&name)) {
                        (0, true) => "dependency only its tests use",
                        (0, false) => "dependency nothing uses",
                        _ => "dev-dependency nothing uses",
                    };
                    found.push(format!(
                        "{} lists {}, a {section}",
                        package.name, requirement.name
                    ));
                }
            }
        }
        found.sort();
        found
    }
}
