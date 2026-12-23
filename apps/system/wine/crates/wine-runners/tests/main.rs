use std::path::Path;

use wine_runners::{
    CpuLevel, GameDatabase, Origin, Requirement, Runners, Source, releases_from_json,
};
use wine_runtime::RuntimeId;

fn cachyos() -> String {
    std::fs::read_to_string("tests/data/cachyos-releases.json")
        .expect("the release sample is readable")
}

#[test]
fn picks_verified_build_for_the_cpu() {
    let json = cachyos();
    let modern = releases_from_json(Source::ProtonCachyos, &json, CpuLevel::V3).unwrap();
    assert_eq!(
        modern.len(),
        1,
        "prereleases and unverified assets are skipped"
    );
    let release = &modern[0];
    assert_eq!(release.tag, "cachyos-11.0-20261203-slr");
    assert_eq!(release.title, "Version 11.0-20261203");
    assert_eq!(release.published.as_deref(), Some("2026-12-13"));
    assert_eq!(
        release.package.file_name,
        "proton-cachyos-11.0-20261203-slr-x86_64_v3.tar.xz"
    );
    assert_eq!(
        release.package.sha256,
        "f351a2cb295b81ec602ada0bf56343da823c49bd8562c9680362f7058ee892e2"
    );

    let older = releases_from_json(Source::ProtonCachyos, &json, CpuLevel::V2).unwrap();
    assert_eq!(
        older[0].package.file_name,
        "proton-cachyos-11.0-20261203-slr-x86_64.tar.xz"
    );
}

#[test]
fn picks_each_family_asset() {
    let listing = |name: &str| {
        format!(
            r#"[{{"tag_name":"../t","draft":false,"prerelease":false,"assets":[
                {{"name":"{name}","size":2,"browser_download_url":"u","digest":"sha256:ab"}}]}},
                {{"tag_name":"t","draft":false,"prerelease":false,"assets":[
                {{"name":"../{name}","size":9,"browser_download_url":"u","digest":"sha256:ff"}},
                {{"name":"{name}.sha512sum","size":1,"browser_download_url":"u","digest":"sha256:00"}},
                {{"name":"x-aarch64.tar.gz","size":1,"browser_download_url":"u","digest":"sha256:00"}},
                {{"name":"{name}","size":2,"browser_download_url":"u","digest":"sha256:ab"}}]}}]"#
        )
    };
    for (source, name) in [
        (Source::GeProton, "GE-Proton11-19-x86_64.tar.gz"),
        (Source::UmuProton, "UMU-Proton-11.0-2e-x86_64.tar.gz"),
        (Source::DwProton, "dwproton-11.0-19-x86_64.tar.xz"),
        (Source::ProtonEm, "proton-EM-10.0-37-HDR.tar.xz"),
    ] {
        let releases = releases_from_json(source, &listing(name), CpuLevel::V4).unwrap();
        assert_eq!(releases.len(), 1, "{source:?} keeps only plain names");
        assert_eq!(releases[0].package.file_name, name, "{source:?}");
        assert_eq!(releases[0].package.sha256, "ab");
        assert_eq!(releases[0].title, "t");
    }
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn proton(folder: &Path, app_id: Option<&str>) {
    let requirement = app_id
        .map(|id| format!("\"require_tool_appid\" \"{id}\"\n"))
        .unwrap_or_default();
    write(
        &folder.join("toolmanifest.vdf"),
        &format!(
            "\"manifest\"\n{{\n\"version\" \"2\"\n\"commandline\" \"/proton %verb%\"\n{requirement}\"compatmanager_layer_name\" \"proton\"\n}}\n"
        ),
    );
    write(&folder.join("proton"), "#!/usr/bin/env python3\n");
}

#[test]
fn lists_installed_and_steam_runners() {
    let root = tempfile::tempdir().unwrap();
    let managed = root.path().join("runners");
    let steam = root.path().join("compatibilitytools.d");

    let ge = managed.join("GE-Proton11-19");
    proton(&ge, Some("4183110"));
    write(
        &ge.join("compatibilitytool.vdf"),
        "\"compatibilitytools\" { \"compat_tools\" { \"GE-Proton11-19\" { // tool\n\"display_name\" \"GE-Proton 11-19\" } } }",
    );
    write(&ge.join("files/lib/wine/x86_64-unix/winewayland.so"), "");
    write(&ge.join("protonfixes/winetricks"), "#!/bin/sh\n");
    proton(&steam.join("GE-Proton7-55"), Some("1391110"));
    proton(&steam.join("proton-cachyos-native"), None);
    proton(&steam.join("GE-Proton11-19"), Some("4183110"));
    write(
        &steam.join("SteamLinuxRuntime_4/toolmanifest.vdf"),
        "\"manifest\" { \"commandline\" \"/_v2-entry-point --verb=%verb% --\" \"compatmanager_layer_name\" \"container-runtime\" }",
    );

    let installer =
        wine_install::Installer::new(rikka_net::Client::new(), root.path().join("downloads"));
    let runners = Runners::new(&managed, vec![steam.clone()], installer).list();
    let names: Vec<&str> = runners.iter().map(|runner| runner.name.as_str()).collect();
    assert_eq!(
        names,
        ["proton-cachyos-native", "GE-Proton11-19", "GE-Proton7-55"]
    );

    let ge = runners
        .iter()
        .find(|runner| runner.name == "GE-Proton11-19")
        .unwrap();
    assert_eq!(ge.origin, Origin::Managed);
    assert_eq!(ge.display_name, "GE-Proton 11-19");
    assert_eq!(ge.source, Some(Source::GeProton));
    assert_eq!(ge.requirement, Requirement::Runtime(RuntimeId::SteamRt4));
    assert!(ge.capabilities.wayland && ge.capabilities.winetricks);
    assert_eq!(
        ge.command("waitforexitandrun"),
        [
            format!("{}/proton", ge.path.display()),
            "waitforexitandrun".to_owned()
        ]
    );

    let old = runners
        .iter()
        .find(|runner| runner.name == "GE-Proton7-55")
        .unwrap();
    assert_eq!(old.origin, Origin::Steam);
    assert_eq!(
        old.requirement,
        Requirement::Unsupported("1391110".to_owned())
    );
    let native = runners
        .iter()
        .find(|runner| runner.name == "proton-cachyos-native")
        .unwrap();
    assert_eq!(native.requirement, Requirement::Host);
    assert!(!native.capabilities.wayland);
}

#[test]
fn finds_games_by_title_and_executable() {
    let database = GameDatabase::parse(
        "TITLE,STORE,CODENAME,UMU_ID,COMMON ACRONYM (Optional),NOTE (Optional),EXE_STRINGS (Optional)\n\
         Borderlands 3,egs,Catnip,umu-397540,bl3,,\n\
         Borderlands 3,steam,397540,umu-397540,bl3,,\n\
         \"Hello, World\",none,none,umu-12345,,\"a \"\"quoted\"\" note\",Hello.exe|launcher.exe\n",
    );
    assert_eq!(database.search("hello", 5).len(), 1);
    assert_eq!(database.search("borderlands", 5)[0].umu_id, "umu-397540");
    let hello = database.by_executable("LAUNCHER.EXE").unwrap();
    assert_eq!(hello.title, "Hello, World");
    assert_eq!(database.by_id("umu-12345"), Some(hello));
    assert!(database.search("", 5).is_empty());
}
