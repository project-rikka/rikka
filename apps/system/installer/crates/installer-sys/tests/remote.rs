use std::{os::unix::net::UnixStream, thread};

use installer_core::Secret;
use installer_sys::{Command, DemoHost, Error, Event, Host, Mode, RemoteHost, install, serve};

use crate::support::{FailingHost, answers};

fn served(host: impl Host + 'static) -> (RemoteHost, thread::JoinHandle<()>) {
    let (near, far) = UnixStream::pair().expect("a socket pair");
    let reader = far.try_clone().expect("the socket clones");
    let helper = thread::spawn(move || {
        serve(&host, reader, far).expect("the helper serves until the end");
    });
    let sender = near.try_clone().expect("the socket clones");
    let remote = RemoteHost::over(sender, near).expect("the helper answers");
    (remote, helper)
}

#[test]
fn forwards_every_host_call() {
    let (remote, helper) = served(DemoHost::default());
    assert_eq!(remote.mode(), Mode::Demo);
    assert_eq!(remote.euid(), 0);
    assert!(remote.exists("/sys/firmware/efi"));
    assert!(!remote.exists("/nowhere"));
    assert!(remote.which("sgdisk"));
    assert!(
        remote
            .read("/proc/meminfo")
            .expect("meminfo reads")
            .starts_with("MemTotal:")
    );
    assert!(
        remote
            .capture(&Command::new("lsblk").arg("--json"))
            .expect("lsblk answers")
            .contains("nvme0n1")
    );
    let mut lines = Vec::new();
    let output = remote
        .execute(&Command::new("sgdisk").arg("--zap-all"), &mut |line| {
            lines.push(line.to_owned());
        })
        .expect("sgdisk runs");
    assert!(output.succeeded());
    assert_eq!(lines, ["The operation has completed successfully."]);
    assert!(
        !remote
            .read_bytes("/backups/laptop.rikka-backup")
            .expect("the demo backup reads")
            .is_empty()
    );
    assert!(matches!(
        remote.read("/nowhere"),
        Err(Error::Io { path, .. }) if path == "/nowhere"
    ));

    drop(remote);
    helper
        .join()
        .expect("the helper stops when the link closes");
}

#[test]
fn installs_through_the_helper() {
    let (remote, helper) = served(DemoHost::default());
    let mut events = Vec::new();
    install(&remote, &answers(), &mut |event| events.push(event));
    assert!(
        events.iter().any(|event| matches!(event, Event::Finished)),
        "{events:?}"
    );
    assert!(
        events
            .iter()
            .any(|event| matches!(event, Event::Log(line) if line == "installation finished!"))
    );
    drop(remote);
    helper
        .join()
        .expect("the helper stops when the link closes");
}

#[test]
fn failures_cross_the_link_intact() {
    let (remote, helper) = served(FailingHost::new("mkfs.btrfs"));
    let failed = remote.run(&Command::new("mkfs.btrfs").arg("/dev/nvme0n1p2"));
    assert!(matches!(
        failed,
        Err(Error::Failed { status: 1, stderr, .. }) if stderr.contains("rigged")
    ));
    let sent = remote.run(
        &Command::new("cryptsetup")
            .arg("open")
            .stdin(Secret::from("hunter2")),
    );
    assert!(sent.is_ok());
    drop(remote);
    helper
        .join()
        .expect("the helper stops when the link closes");
}
