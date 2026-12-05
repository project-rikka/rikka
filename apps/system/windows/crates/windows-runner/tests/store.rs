use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use windows_runner::{Defect, Error, Family, Version};

use crate::support::{Scratch, write_tool};

#[test]
fn list_reads_display_names_and_identities() {
    let scratch = Scratch::new();
    let root = scratch.runners.root();
    let tools = [
        (
            "GE-Proton11-16-x86_64",
            Some("GE-Proton11-16"),
            Some((Family::GeProton, "11-16")),
        ),
        (
            "dwproton-11.0-18-x86_64",
            Some("dwproton-11.0-18-x86_64"),
            Some((Family::DwProton, "11.0-18")),
        ),
        (
            "proton-cachyos-11.0-20261015-slr-x86_64",
            Some("proton-cachyos-11.0-20261015-slr-x86_64 (Steam Linux Runtime)"),
            Some((Family::ProtonCachyOs, "11.0-20261015-slr")),
        ),
        (
            "proton-EM-10.0-37-HDR",
            Some("proton-EM-10.0-37-HDR"),
            Some((Family::ProtonEm, "10.0-37-HDR")),
        ),
        (
            "UMU-Proton-11.0-2e-x86_64",
            Some("UMU-Proton-11.0-2e"),
            Some((Family::UmuProton, "11.0-2e")),
        ),
        ("Proton 9.0", None, None),
    ];
    for (folder, display_name, _) in &tools {
        write_tool(&root.join(folder), *display_name, 4_183_110);
    }
    fs::create_dir_all(root.join("broken")).expect("broken folder");
    fs::create_dir_all(root.join(".staging/leftover")).expect("hidden folder");

    let listing = scratch.runners.list().expect("store lists");

    assert_eq!(listing.runners.len(), tools.len());
    for (folder, display_name, identity) in tools {
        let runner = listing
            .runners
            .iter()
            .find(|runner| runner.name == folder)
            .expect("runner listed");
        assert_eq!(runner.display_name, display_name.unwrap_or(folder));
        assert_eq!(
            runner
                .identity
                .as_ref()
                .map(|identity| (identity.family, identity.version.clone())),
            identity.map(|(family, version)| (family, Version::new(version))),
            "{folder}"
        );
        assert_eq!(runner.required_app_id(), Some(4_183_110));
        assert_eq!(runner.proton(), root.join(folder).join("proton"));
    }
    let [rejected] = listing.rejected.as_slice() else {
        panic!("one rejected folder expected");
    };
    assert_eq!(rejected.path, root.join("broken"));
    assert!(matches!(
        rejected.error,
        Error::NotTool {
            defect: Defect::MissingManifest,
            ..
        }
    ));
}

#[test]
fn import_copies_tool_with_links_and_modes() {
    let scratch = Scratch::new();
    let source = scratch
        .folder
        .path()
        .join("elsewhere/GE-Proton11-16-x86_64");
    write_tool(&source, Some("GE-Proton11-16"), 4_183_110);

    let runner = scratch.runners.import(&source).expect("import succeeds");

    assert_eq!(
        runner.path,
        scratch.runners.root().join("GE-Proton11-16-x86_64")
    );
    assert_eq!(
        fs::read_link(runner.path.join("files/bin/msidb")).expect("link kept"),
        Path::new("wine")
    );
    let mode = fs::metadata(runner.proton())
        .expect("proton")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o755);
    assert!(source.join("proton").is_file(), "source stays");
    assert!(matches!(
        scratch.runners.import(&source),
        Err(Error::AlreadyInstalled(name)) if name == "GE-Proton11-16-x86_64"
    ));
}

#[test]
fn import_rejects_folders_that_are_not_tools() {
    let scratch = Scratch::new();
    let missing = scratch.folder.path().join("missing");
    write_tool(&missing, None, 1_628_350);
    fs::remove_file(missing.join("proton")).expect("proton removed");
    let plain = scratch.folder.path().join("plain");
    write_tool(&plain, None, 1_628_350);
    fs::set_permissions(plain.join("proton"), fs::Permissions::from_mode(0o644))
        .expect("mode changed");

    for (source, expected) in [
        (missing, Defect::MissingProton),
        (plain, Defect::ProtonNotExecutable),
    ] {
        match scratch.runners.import(&source) {
            Err(Error::NotTool { defect, .. }) => assert_eq!(defect, expected),
            other => panic!("{expected:?} expected, got {other:?}"),
        }
    }
    assert!(
        scratch
            .runners
            .list()
            .expect("store lists")
            .runners
            .is_empty()
    );
}

#[test]
fn remove_deletes_runner() {
    let scratch = Scratch::new();
    write_tool(
        &scratch.runners.root().join("GE-Proton11-16-x86_64"),
        Some("GE-Proton11-16"),
        4_183_110,
    );

    scratch
        .runners
        .remove("GE-Proton11-16-x86_64")
        .expect("removal succeeds");

    assert!(matches!(
        scratch.runners.get("GE-Proton11-16-x86_64"),
        Err(Error::NotInstalled(_))
    ));
    assert!(matches!(
        scratch.runners.remove("GE-Proton11-16-x86_64"),
        Err(Error::NotInstalled(_))
    ));
    assert!(
        scratch
            .runners
            .list()
            .expect("store lists")
            .runners
            .is_empty()
    );
}

#[test]
fn names_cannot_leave_the_store() {
    let scratch = Scratch::new();

    for name in ["../outside", ".locks", "a/b", "", "/etc"] {
        assert!(
            matches!(scratch.runners.get(name), Err(Error::InvalidName(_))),
            "{name:?}"
        );
        assert!(
            matches!(scratch.runners.remove(name), Err(Error::InvalidName(_))),
            "{name:?}"
        );
    }
}
