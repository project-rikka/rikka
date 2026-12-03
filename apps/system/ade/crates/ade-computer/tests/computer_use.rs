use ade_computer::Computer;
use ade_tools::Toolbox;
use ade_tools::{BASH, COMPUTER, facts};
use rikka_tool::json;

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

#[tokio::test]
async fn commands_run_without_a_display_when_the_machine_cannot_start() {
    let folder = tempfile::tempdir().expect("temp dir should be created");
    let toolbox = fitted(folder.path());
    let name = named(BASH);
    let bash = toolbox
        .functions()
        .iter()
        .find(|function| function.name() == name)
        .expect("bash is declared");

    let reply = bash
        .call(json!({ "command": "echo ${WAYLAND_DISPLAY-none}" }))
        .await
        .expect("the command should run");
    let text = reply.text();
    assert!(
        text.starts_with("(the machine failed to start: ")
            && text.contains("programs run without a display)"),
        "{text}"
    );
    assert!(text.ends_with("\n\nnone"), "{text}");
}

#[tokio::test]
async fn invalid_batch_runs_nothing() {
    let folder = tempfile::tempdir().expect("temp dir should be created");
    let toolbox = fitted(folder.path());
    let name = named(COMPUTER);
    let computer = toolbox
        .functions()
        .iter()
        .find(|function| function.name() == name)
        .expect("the computer is declared");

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
    let machine = toolbox.machine().expect("the toolbox has its machine");
    let computer = Computer::of(machine).expect("the machine is a computer");
    assert!(!computer.status().is_open());
}
