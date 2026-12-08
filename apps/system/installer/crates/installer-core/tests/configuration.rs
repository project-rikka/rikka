use installer_core::{
    Answers, BOOT_MOUNT, EFI_MOUNT, Filesystem, GpuVendor, LOCALES, SECRETS_DIR, Secret, Storage,
};
use rikka_nix_edit::{AttrPath, Document, Expr};

use crate::support::{answers, erase, file, generated, gpu, windows};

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
                storage: erase(
                    match encrypt {
                        true => Filesystem::Ext4,
                        false => Filesystem::Btrfs,
                    },
                    encrypt,
                    !flag(3),
                ),
                english_messages: flag(1),
                openssh: flag(2),
                ssh_password_auth: flag(2) && encrypt,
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
        storage: erase(Filesystem::Btrfs, true, true),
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
        storage: erase(Filesystem::Ext4, false, false),
        ..answers()
    };
    for answers in [answers(), everything, plain, beside_windows()] {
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
fn live_medium_lock_is_written_beside_the_flake() {
    let lock = r#"{"nodes": {"root": {}}, "root": "root", "version": 7}"#;
    let pinned = generated(&Answers {
        lock: Some(lock.to_owned()),
        ..answers()
    });
    assert_eq!(file(&pinned, "flake.lock"), lock);
    assert!(
        !generated(&answers())
            .iter()
            .any(|file| file.path.ends_with("/flake.lock"))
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

fn beside_windows() -> Answers {
    let mut storage = Storage::new(vec![windows(100)]);
    storage.method = installer_core::Method::Manual;
    let free = *storage.manual.disks()[0].free().last().expect("free space");
    storage
        .manual
        .install_into(0, free, Filesystem::Btrfs, false)
        .expect("it fits");
    Answers {
        storage,
        ..answers()
    }
}

#[test]
fn boot_partition_split_reaches_the_boot_module() {
    for (answers, split) in [(answers(), false), (beside_windows(), true)] {
        let files = generated(&answers);
        let boot =
            Document::parse(file(&files, "rikka/boot.nix")).expect("output should parse as Nix");
        let mount = |path: &str| boot.get::<String>(path).expect("it reads");
        assert_eq!(
            mount("boot.loader.efi.efiSysMountPoint"),
            split.then(|| EFI_MOUNT.to_owned())
        );
        assert_eq!(
            mount("boot.loader.systemd-boot.xbootldrMountPoint"),
            split.then(|| BOOT_MOUNT.to_owned())
        );
    }
}

#[test]
fn filesystem_options_follow_formatted_mounts() {
    let files = generated(&beside_windows());
    let configuration =
        Document::parse(file(&files, "configuration.nix")).expect("output should parse as Nix");
    for point in ["/", "/home", "/nix", "/.snapshots"] {
        assert_eq!(
            configuration.get::<Vec<String>>(["fileSystems", point, "options"]),
            Ok(Some(vec![
                "compress=zstd:1".to_owned(),
                "noatime".to_owned()
            ])),
            "{point}"
        );
    }
    for point in [BOOT_MOUNT, EFI_MOUNT] {
        assert_eq!(
            configuration.get::<Vec<String>>(["fileSystems", point, "options"]),
            Ok(None),
            "{point}"
        );
    }
}
