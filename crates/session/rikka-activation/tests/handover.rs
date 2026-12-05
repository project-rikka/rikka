use std::os::fd::AsFd;
use std::os::unix::net::UnixListener;
use std::process::{Command, Stdio};

use rikka_activation::{Handover, Role};

#[test]
fn handed_sockets_follow_the_listen_fds_protocol() {
    let folder = tempfile::tempdir().expect("temp dir should be created");
    let wayland = UnixListener::bind(folder.path().join("wayland")).expect("socket should bind");
    let bus = UnixListener::bind(folder.path().join("bus")).expect("socket should bind");

    let mut command = Command::new("bash");
    command
        .arg("-c")
        .arg(concat!(
            "printf '%s ' \"$(( LISTEN_PID == $$ ))\" \"$LISTEN_FDS\" \"$LISTEN_FDNAMES\" ",
            "\"${HANDOVER_GONE-unset}\" \"$HANDOVER_SET\"; ",
            "[ -S /proc/self/fd/3 ] && [ -S /proc/self/fd/4 ] && echo sockets"
        ))
        .env("HANDOVER_SET", "kept")
        .env_remove("HANDOVER_GONE")
        .stdin(Stdio::null())
        .stdout(Stdio::piped());
    let child = Handover::new()
        .socket(Role::Wayland, wayland.as_fd())
        .and_then(|handover| handover.socket(Role::Bus, bus.as_fd()))
        .expect("sockets should be duplicated")
        .spawn(command)
        .expect("bash should start");
    let output = child.wait_with_output().expect("bash should finish");

    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "1 2 wayland:bus unset kept sockets\n"
    );
}
