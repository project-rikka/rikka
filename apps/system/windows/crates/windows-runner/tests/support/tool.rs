use std::fmt::Write as _;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

use rikka_archive::ArchiveWriter;
use sha2::{Digest, Sha256, Sha512};

pub(crate) fn write_tool(folder: &Path, display_name: Option<&str>, app_id: u32) {
    fs::create_dir_all(folder.join("files/bin")).expect("tool folders");
    fs::write(
        folder.join("toolmanifest.vdf"),
        format!(
            "\"manifest\"\n{{\n  \"version\" \"2\"\n  \"commandline\" \"/proton %verb%\"\n  \"require_tool_appid\" \"{app_id}\"\n  \"use_sessions\" \"1\"\n  \"compatmanager_layer_name\" \"proton\"\n}}\n"
        ),
    )
    .expect("tool manifest");
    if let Some(display_name) = display_name {
        fs::write(
            folder.join("compatibilitytool.vdf"),
            format!(
                "\"compatibilitytools\"\n{{\n  \"compat_tools\"\n  {{\n    \"{display_name}\" // Internal name\n    {{\n      \"install_path\" \".\"\n      \"display_name\" \"{display_name}\"\n    }}\n  }}\n}}\n"
            ),
        )
        .expect("compatibility tool");
    }
    let proton = folder.join("proton");
    fs::write(&proton, "#!/usr/bin/env python3\n").expect("proton script");
    fs::set_permissions(&proton, fs::Permissions::from_mode(0o755)).expect("proton mode");
    fs::write(folder.join("files/bin/wine"), b"wine").expect("wine");
    symlink("wine", folder.join("files/bin/msidb")).expect("symlink");
}

pub(crate) fn archive(output: &Path, folders: &[&Path]) {
    let mut writer = ArchiveWriter::create(output).expect("archive created");
    for folder in folders {
        let name = folder
            .file_name()
            .and_then(|name| name.to_str())
            .expect("folder name");
        writer.add_path_as(folder, name).expect("folder added");
    }
    writer.finish().expect("archive finished");
}

pub(crate) enum Algorithm {
    Sha256,
    Sha512,
}

pub(crate) fn digest(path: &Path, algorithm: Algorithm) -> String {
    let bytes = fs::read(path).expect("archive is readable");
    let digest = match algorithm {
        Algorithm::Sha256 => Sha256::digest(&bytes).to_vec(),
        Algorithm::Sha512 => Sha512::digest(&bytes).to_vec(),
    };
    digest.iter().fold(String::new(), |mut text, byte| {
        write!(text, "{byte:02x}").expect("hex digit");
        text
    })
}

pub(crate) fn listing(origin: &str, tag: &str, assets: &[(&str, Option<String>)]) -> String {
    let assets: Vec<serde_json::Value> = assets
        .iter()
        .map(|(name, digest)| {
            serde_json::json!({
                "name": name,
                "size": 1,
                "browser_download_url": format!("{origin}/download/{tag}/{name}"),
                "digest": digest,
            })
        })
        .collect();
    serde_json::json!([{
        "tag_name": tag,
        "name": tag,
        "draft": false,
        "prerelease": false,
        "published_at": "2026-12-01T01:15:25Z",
        "assets": assets,
    }])
    .to_string()
}
