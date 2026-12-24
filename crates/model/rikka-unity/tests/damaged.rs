use std::path::Path;

use rikka_model::{Import, ModelFile, registry};
use rikka_test_property::{Damaged, Property, Source};
use rikka_types::CancelToken;

use crate::avatar::packed;

fn import(file: &Path) {
    let shipped = registry();
    let Some(container) = shipped.container_for(file) else {
        return;
    };
    let Ok(members) = container.members(file, &CancelToken::new()) else {
        return;
    };
    for member in members.entries() {
        let chosen = ModelFile::new(file).with_member(&member.name);
        let _ = Import::file(&chosen, shipped.clone()).run();
    }
}

fn unpacked(file: &Path) -> Vec<(String, Vec<u8>)> {
    let packed = std::fs::File::open(file).expect("the package opens");
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(packed));
    archive
        .entries()
        .expect("the package lists its entries")
        .map(|entry| {
            let mut entry = entry.expect("an entry");
            let name = entry.path().expect("a name").to_string_lossy().into_owned();
            let mut bytes = Vec::new();
            std::io::Read::read_to_end(&mut entry, &mut bytes).expect("its bytes");
            (name, bytes)
        })
        .collect()
}

fn repacked(file: &Path, entries: &[(String, Vec<u8>)]) {
    let target = std::fs::File::create(file).expect("package is created");
    let encoder = flate2::write::GzEncoder::new(target, flate2::Compression::fast());
    let mut builder = tar::Builder::new(encoder);
    for (name, bytes) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_size(bytes.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder
            .append_data(&mut header, name, bytes.as_slice())
            .expect("entry is packed");
    }
    builder
        .into_inner()
        .expect("package is finished")
        .finish()
        .expect("package is compressed");
}

fn damage(source: &mut Source, whole: &[u8]) -> Damaged {
    match std::str::from_utf8(whole) {
        Ok(text) => source.damage_text(text),
        Err(_) => source.damage(whole),
    }
}

#[test]
fn damaged_assets_never_panic() {
    let folder = tempfile::tempdir().expect("scratch folder");
    let file = folder.path().join("Avatar.unitypackage");
    packed(&file, &crate::support::avatar(&["Body", "Hair"]));
    let entries = unpacked(&file);
    Property::new().cases(512).check(
        |source| {
            let at = source.below(entries.len());
            (at, damage(source, &entries[at].1))
        },
        |(at, damaged)| {
            let mut entries = entries.clone();
            entries[at].1 = damaged.0;
            repacked(&file, &entries);
            import(&file);
        },
    );
}

#[test]
fn damaged_packages_never_panic() {
    let folder = tempfile::tempdir().expect("scratch folder");
    let file = folder.path().join("Avatar.unitypackage");
    packed(&file, &crate::support::avatar(&["Body", "Hair"]));
    let whole = std::fs::read(&file).expect("the package reads");
    Property::new().cases(512).check(
        |source| source.damage(&whole),
        |damaged| {
            std::fs::write(&file, &damaged.0).expect("the package is written");
            import(&file);
        },
    );
}
