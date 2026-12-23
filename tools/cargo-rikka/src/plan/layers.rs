use std::collections::{HashMap, HashSet};
use std::path::Path;

use super::{Metadata, Package, RequirementKind};

const EVERYTHING_BELOW: &str = "/**";

pub(crate) fn violations(metadata: &Metadata, root: &Path) -> Vec<String> {
    let members: HashSet<&str> = metadata
        .workspace_members
        .iter()
        .map(String::as_str)
        .collect();
    let packages: HashMap<&Path, &Package> = metadata
        .packages
        .iter()
        .filter(|package| package.is_ours())
        .filter_map(|package| Some((package.root().ok()?, package)))
        .collect();
    let folder_of = |package: &Package| {
        package
            .root()
            .ok()
            .and_then(|folder| folder.strip_prefix(root).ok())
            .map(|folder| folder.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let mut found = Vec::new();
    let checked = packages
        .values()
        .filter(|package| members.contains(package.id.as_str()));
    for package in checked {
        let folder = folder_of(package);
        let declared = package.declared();
        for requirement in &package.dependencies {
            let Some(used) = requirement
                .path
                .as_deref()
                .and_then(|path| packages.get(path))
            else {
                continue;
            };
            let used_declared = used.declared();
            if let Some(visibility) = &used_declared.visibility
                && !visibility.iter().any(|pattern| admits(pattern, &folder))
            {
                found.push(format!(
                    "{folder} depends on {}, which only serves {}",
                    folder_of(used),
                    visibility.join(", ")
                ));
            }
            let only_tests = requirement.kind == Some(RequirementKind::Dev) || declared.test_only;
            if used_declared.test_only && !only_tests {
                found.push(format!(
                    "{folder} depends on {} outside its tests, but it serves only tests",
                    folder_of(used)
                ));
            }
        }
    }
    found.sort();
    found
}

pub(crate) fn admits(pattern: &str, folder: &str) -> bool {
    match pattern.strip_suffix(EVERYTHING_BELOW) {
        Some(top) => folder
            .strip_prefix(top)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/')),
        None => pattern == folder,
    }
}
