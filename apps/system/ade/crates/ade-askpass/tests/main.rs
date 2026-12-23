use ade_tools::{BASH, Toolbox, facts};
use rikka_llm::json;

const HELPER: &str = env!("CARGO_BIN_EXE_rikka-ade-askpass");

#[tokio::test]
async fn helper_learns_why_a_caller_sudo_did_not_start_is_refused() {
    let folder = tempfile::tempdir().expect("temp dir should be created");
    let toolbox = Toolbox::builder(folder.path())
        .askpass(HELPER)
        .build()
        .expect("tools should be declared");
    let facts = facts().expect("shipped documents should parse");
    let name = facts
        .get(&format!("{BASH}_tool"))
        .expect("the tool has a name");

    let reply = toolbox
        .functions()
        .iter()
        .find(|function| function.name() == name)
        .expect("the tool is declared")
        .call(json!({ "command": "\"$SUDO_ASKPASS\" 'Password:'" }))
        .await
        .expect("call input should parse");

    assert!(reply.is_failed(), "{}", reply.text());
    assert!(
        reply
            .text()
            .contains("ADE refused: the helper was not started by sudo"),
        "{}",
        reply.text()
    );
}
