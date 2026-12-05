use std::io::Read as _;
use std::os::unix::net::UnixStream;
use std::time::Duration;

use ade_computer::Computer;
use ade_tools::Toolbox;
use ade_tools::{BASH, COMPUTER, facts};
use rikka_tool::json;

const REFUSAL: Duration = Duration::from_secs(30);

fn named(stem: &str) -> String {
    facts()
        .expect("shipped documents should parse")
        .get(&format!("{stem}_tool"))
        .expect("every tool should have a name")
        .to_owned()
}

fn fitted(folder: &std::path::Path) -> Toolbox {
    Toolbox::builder(folder)
        .machine(Computer::new())
        .build()
        .expect("tools should be declared")
}

fn function<'a>(toolbox: &'a Toolbox, stem: &str) -> &'a rikka_tool::Function {
    let name = named(stem);
    toolbox
        .functions()
        .iter()
        .find(|function| function.name() == name)
        .expect("the tool is declared")
}

fn computer_of(toolbox: &Toolbox) -> &Computer {
    let machine = toolbox.machine().expect("the toolbox has its machine");
    Computer::of(machine).expect("the machine is a computer")
}

#[tokio::test]
async fn commands_see_only_the_conversations_screen_and_leave_it_off() {
    let folder = tempfile::tempdir().expect("temp dir should be created");
    let toolbox = fitted(folder.path());

    let reply = function(&toolbox, BASH)
        .call(json!({ "command": "echo \"$WAYLAND_DISPLAY ${WAYLAND_SOCKET-unset}\"" }))
        .await
        .expect("the command should run");
    let text = reply.text();
    assert!(text.starts_with("rikka-computer-"), "{text}");
    assert!(text.trim_end().ends_with(" unset"), "{text}");
    assert!(!computer_of(&toolbox).status().is_open());
}

#[tokio::test]
async fn a_connection_the_machine_cannot_serve_is_refused() {
    let folder = tempfile::tempdir().expect("temp dir should be created");
    let toolbox = fitted(folder.path());
    let reply = function(&toolbox, BASH)
        .call(json!({ "command": "printf %s \"$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY\"" }))
        .await
        .expect("the command should run");
    let socket = reply.text().to_owned();

    for _ in 0..2 {
        let mut stream = UnixStream::connect(&socket).expect("the screen should accept");
        stream
            .set_read_timeout(Some(REFUSAL))
            .expect("the timeout should apply");
        let mut byte = [0_u8; 1];
        assert_eq!(
            stream.read(&mut byte).expect("the screen should hang up"),
            0
        );
    }
    assert!(!computer_of(&toolbox).status().is_open());

    let refused = function(&toolbox, COMPUTER)
        .call(json!({ "actions": [{ "action": "screenshot" }] }))
        .await
        .expect("the batch should run");
    assert!(
        refused
            .text()
            .starts_with("screenshot failed: the machine failed to start: "),
        "{}",
        refused.text()
    );
}

#[tokio::test]
async fn invalid_batch_runs_nothing() {
    let folder = tempfile::tempdir().expect("temp dir should be created");
    let toolbox = fitted(folder.path());
    let computer = function(&toolbox, COMPUTER);

    for (actions, refusal) in [
        (json!([]), "no actions given"),
        (
            json!([{ "action": "screenshot" }, { "action": "fly" }]),
            "action 2 (fly): unknown action \"fly\"",
        ),
        (
            json!([{ "action": "zoom", "region": [40, 40, 10, 10] }]),
            "action 1 (zoom): invalid region [40, 40, 10, 10]",
        ),
    ] {
        let refused = computer
            .call(json!({ "actions": actions }))
            .await
            .expect_err("an invalid batch should be refused");
        assert_eq!(refused, refusal);
    }
    assert!(!computer_of(&toolbox).status().is_open());
}
