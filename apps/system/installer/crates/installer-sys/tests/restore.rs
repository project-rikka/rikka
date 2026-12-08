use installer_core::{Answers, Secret, Start};
use installer_sys::{DEMO_PASSPHRASE, DRIVES, DemoHost, Host, find_backups, read_restore};

#[test]
fn finds_backups_on_drives_it_may_read() {
    let host = DemoHost::default();
    let disks = installer_sys::disks(&host).expect("the demo machine has disks");
    let found = find_backups(&host, &disks);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].drive, "Windows");
    assert!(found[0].path.starts_with(&format!("{DRIVES}/nvme0n1p3/")));

    let journal = host.journal();
    assert!(
        journal.iter().any(
            |entry| entry == &format!("mount -t ntfs3 -o ro /dev/nvme0n1p3 {DRIVES}/nvme0n1p3")
        ),
        "{journal:#?}"
    );
    assert!(
        !journal
            .iter()
            .any(|entry| entry.starts_with("mount ") && entry.contains("/dev/sdb")),
        "the live medium is never mounted: {journal:#?}"
    );
}

#[test]
fn reads_a_backup_after_staging_it() {
    let host = DemoHost::default();
    let disks = installer_sys::disks(&host).expect("the demo machine has disks");
    let found = find_backups(&host, &disks);
    let mut answers = Answers {
        start: Start::Backup,
        backup_path: found[0].path.clone(),
        backup_passphrase: Secret::from(DEMO_PASSPHRASE),
        ..Answers::default()
    };

    let restored = read_restore(&host, &answers).expect("the demo backup opens");
    assert_eq!(restored.declared_for.as_deref(), Some("eldo"));
    restored
        .prefill(&mut answers)
        .expect("the demo modules parse");
    assert_eq!(answers.hostname, "laptop");
    assert_eq!(answers.username, "eldo");

    answers.backup_passphrase = Secret::from("not it");
    assert!(read_restore(&host, &answers).is_err());
}
