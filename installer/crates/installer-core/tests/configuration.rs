use installer_core::{Answers, Filesystem, GpuVendor, LOCALES, SECRETS_DIR, Secret, Swap};
use rikka_nix_edit::{AttrPath, Document, Expr};

use crate::support::{answers, file, generated, gpu};

fn variations() -> Vec<Answers> {
    let buses = [
        Vec::new(),
        vec![
            gpu(GpuVendor::Intel, 0x5917, "i915"),
            gpu(GpuVendor::Nvidia, 0x2882, "nouveau"),
        ],
        vec![
            gpu(GpuVendor::Amd, 0x73FF, "amdgpu"),
            gpu(GpuVendor::Nvidia, 0x1B80, "nouveau"),
        ],
    ];
    LOCALES
        .iter()
        .enumerate()
        .map(|(index, locale)| {
            let flag = |bit: usize| index & (1 << bit) != 0;
            let encrypt = flag(0);
            Answers {
                locale,
                encrypt,
                passphrase: Secret::from("a long passphrase"),
                english_messages: flag(1),
                openssh: flag(2),
                ssh_password_auth: flag(2) && encrypt,
                swap: if flag(3) {
                    Swap::None
                } else {
                    Swap::Zram { percent: 50 }
                },
                filesystem: if encrypt {
                    Filesystem::Ext4
                } else {
                    Filesystem::Btrfs
                },
                sudo_rs: flag(1),
                allow_unfree: flag(2) || encrypt,
                nvidia: encrypt,
                gpus: buses[index % buses.len()].clone(),
                full_name: r#"Eldo "the ${escape}" Debug"#.to_owned(),
                ..answers()
            }
        })
        .collect()
}

#[test]
fn all_answers_render_nix() {
    for answers in variations() {
        for file in generated(&answers) {
            if file.path.ends_with(".nix") {
                assert!(
                    Document::parse(file.contents.as_str()).is_ok(),
                    "{}\n{}",
                    file.path,
                    file.contents
                );
            }
        }
    }
}

#[test]
fn rendered_nix_is_nixfmt_clean() {
    let everything = Answers {
        encrypt: true,
        english_messages: true,
        openssh: true,
        ssh_password_auth: true,
        set_root_password: true,
        root_password: Secret::from("another long password"),
        sudo_rs: true,
        allow_unfree: true,
        nvidia: true,
        gpus: vec![
            gpu(GpuVendor::Amd, 0x73FF, "amdgpu"),
            gpu(GpuVendor::Nvidia, 0x1B80, "nouveau"),
        ],
        full_name: r#"Eldo "the ${escape}" Debug"#.to_owned(),
        ..answers()
    };
    let plain = Answers {
        locale: installer_core::Locale::find("en_US.UTF-8")
            .expect("entry should be in the catalog"),
        filesystem: Filesystem::Ext4,
        swap: Swap::None,
        ..answers()
    };
    for answers in [answers(), everything, plain] {
        for file in generated(&answers) {
            if file.path.ends_with(".nix") {
                rikka_test_nixfmt::assert_formatted(&file.contents);
            }
        }
    }
}

#[test]
fn escapes_unvalidated_hostname() {
    let answers = Answers {
        hostname: r#"a" ; imports = [ ./evil.nix ]; x = ""#.to_owned(),
        ..answers()
    };
    let files = generated(&answers);
    let flake = Document::parse(file(&files, "flake.nix")).expect("output should parse as Nix");
    assert_eq!(
        flake.get::<String>("description"),
        Ok(Some(format!(
            "NixOS configuration for {}",
            answers.hostname
        )))
    );
    assert_eq!(
        flake.paths().expect("document should be an attribute set"),
        [
            "description",
            "inputs.rikka.url",
            "inputs.nixpkgs.follows",
            "outputs",
        ]
        .map(|path| AttrPath::parse(path).expect("path"))
    );
}

#[test]
fn password_hashes_stay_private() {
    let files = generated(&Answers {
        set_root_password: true,
        root_password: Secret::from("another long password"),
        root_password_confirm: Secret::from("another long password"),
        ..answers()
    });

    let secrets: Vec<_> = files.iter().filter(|file| file.secret).collect();
    assert_eq!(secrets.len(), 2);
    for file in secrets {
        assert!(
            file.path.starts_with(&format!("{SECRETS_DIR}/")),
            "{}",
            file.path
        );
        assert_eq!(file.mode, 0o400);
        assert!(file.contents.starts_with("$6$rounds="));
        assert!(!file.contents.contains("correct horse"));
    }
    for file in files.iter().filter(|file| !file.secret) {
        assert!(!file.contents.contains("$6$"), "{}", file.path);
        assert!(!file.contents.contains("correct horse"), "{}", file.path);
        assert!(!file.contents.contains("another long"), "{}", file.path);
    }
}

#[test]
fn apps_module_enables_chosen_apps() {
    let mut chosen = answers();
    chosen.choose_app("paint", false);
    chosen.choose_app("cut", true);
    chosen.choose_app("files", false);
    let files = generated(&chosen);
    let apps = Document::parse(file(&files, "rikka/apps.nix")).expect("output should parse as Nix");
    for (id, enabled) in [
        ("browser", Some(true)),
        ("cut", Some(true)),
        ("paint", None),
        ("files", None),
        ("base", None),
    ] {
        assert_eq!(
            apps.get::<bool>(format!("rikka.apps.{id}.enable")),
            Ok(enabled),
            "{id}"
        );
    }
    let root =
        Document::parse(file(&files, "rikka/default.nix")).expect("output should parse as Nix");
    let imports = root
        .get::<Expr>("imports")
        .expect("it reads")
        .expect("it is there");
    assert!(matches!(imports, Expr::List(paths) if paths.contains(&Expr::path("./apps.nix"))));
}
