use std::fs;

use windows_deps::{Catalog, Error, installed};

use crate::support::Scratch;

fn record(scratch: &Scratch, ids: &[&str]) {
    let entries: Vec<String> = ids
        .iter()
        .map(|id| {
            format!("\"{id}\": {{\"version\": \"1\", \"installed\": \"2026-12-01T00:00:00Z\"}}")
        })
        .collect();
    let document = format!(
        "{{\"format\": \"rikka-windows-dependencies\", \"version\": 1, \"content\": {{\"dependencies\": {{{}}}}}}}\n",
        entries.join(", ")
    );
    fs::write(scratch.prefix.root().join("dependencies.json"), document)
        .expect("record is written");
}

fn ids(scratch: &Scratch, wanted: &[&str]) -> Vec<&'static str> {
    Catalog::standard()
        .plan(&scratch.prefix, wanted)
        .expect("plan resolves")
        .dependencies()
        .iter()
        .map(|dependency| dependency.id)
        .collect()
}

#[test]
fn requirements_come_first() {
    let scratch = Scratch::new();
    assert_eq!(
        ids(&scratch, &["dotnet48", "dotnet40"]),
        ["dotnet40", "dotnet48"]
    );
}

#[test]
fn installed_dependencies_are_skipped() {
    let scratch = Scratch::new();
    record(&scratch, &["dotnet40", "corefonts"]);
    let record = installed(&scratch.prefix).expect("record loads");
    assert!(record.contains("dotnet40"));
    assert_eq!(record.get("corefonts").expect("corefonts").version, "1");
    assert_eq!(
        ids(&scratch, &["dotnet48", "corefonts", "xact"]),
        ["dotnet48", "xact"]
    );
}

#[test]
fn conflicts_are_refused() {
    let scratch = Scratch::new();
    assert!(matches!(
        Catalog::standard().plan(&scratch.prefix, &["vcrun2022", "vcrun2026"]),
        Err(Error::Conflict {
            dependency: "vcrun2026",
            conflicting: "vcrun2022"
        })
    ));
    record(&scratch, &["vcrun2026"]);
    assert!(matches!(
        Catalog::standard().plan(&scratch.prefix, &["vcrun2022"]),
        Err(Error::Conflict { .. })
    ));
}

#[test]
fn unknown_dependencies_are_refused() {
    let scratch = Scratch::new();
    assert!(matches!(
        Catalog::standard().plan(&scratch.prefix, &["vcrun1999"]),
        Err(Error::UnknownDependency(id)) if id == "vcrun1999"
    ));
}

#[test]
fn shared_downloads_count_once() {
    let scratch = Scratch::new();
    let catalog = Catalog::standard();
    let one = catalog.plan(&scratch.prefix, &["xact"]).expect("plan");
    let both = catalog
        .plan(&scratch.prefix, &["xact", "xact_x64"])
        .expect("plan");
    assert_eq!(one.download_size(), both.download_size());
    assert!(catalog.plan(&scratch.prefix, &[]).expect("plan").is_empty());
}
