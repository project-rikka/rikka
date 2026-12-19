use std::path::Path;

use discord_krisp::{Error, Module};

fn touch(folder: &Path, names: &[&str]) {
    for name in names {
        std::fs::write(folder.join(name), b"").unwrap();
    }
}

#[test]
fn incomplete_module_is_rejected() {
    let cases: [(&[&str], &str); 3] = [
        (
            &["krisp-nc-o-med-v7.kef", "krisp-vad-o-v2.kef"],
            "discord_krisp.node",
        ),
        (
            &[
                "discord_krisp.node",
                "krisp-nc-o-nb-v2.kef",
                "krisp-vad-o-v2.kef",
            ],
            "a noise model",
        ),
        (
            &["discord_krisp.node", "krisp-nc-o-med-v7.kef"],
            "a voice activity model",
        ),
    ];
    for (present, expected_missing) in cases {
        let folder = tempfile::tempdir().unwrap();
        touch(folder.path(), present);
        match Module::from_folder(folder.path()) {
            Err(Error::Incomplete { missing, .. }) => assert_eq!(missing, expected_missing),
            other => panic!("{present:?} gave {other:?}"),
        }
    }
}
