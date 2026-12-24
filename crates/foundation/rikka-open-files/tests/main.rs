use std::process::Command;

use rikka_open_files::{raise_limit, restore_limit};
use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};

const LOW: u64 = 256;

fn limit_told_by(command: &mut Command) -> String {
    let output = command.output().expect("a shell runs");
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn shell() -> Command {
    let mut command = Command::new("sh");
    command.args(["-c", "ulimit -n"]);
    command
}

#[test]
fn a_raised_limit_stays_out_of_started_programs() {
    let given = getrlimit(Resource::Nofile);
    let low = Rlimit {
        current: Some(LOW),
        maximum: given.maximum,
    };
    setrlimit(Resource::Nofile, low).expect("the limit lowers");
    let unraised = limit_told_by(restore_limit(&mut shell()));
    assert_eq!(unraised, LOW.to_string());

    raise_limit().expect("the limit rises");
    assert_eq!(getrlimit(Resource::Nofile).current, given.maximum);
    raise_limit().expect("raising twice is harmless");
    let restored = limit_told_by(restore_limit(&mut shell()));
    assert_eq!(restored, LOW.to_string());
}
