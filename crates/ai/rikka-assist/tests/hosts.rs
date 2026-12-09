use rikka_assist::{McpHost, RegisterError, Registered, Registration};
use serde_json::{Value, json};

#[test]
fn claude_desktop_config_keeps_what_it_had() {
    let home = tempfile::tempdir().expect("config home should be created");
    unsafe { std::env::set_var("XDG_CONFIG_HOME", home.path()) };
    let registration = Registration::for_kit("Paint").expect("the program should be found");

    assert!(matches!(
        registration.register(McpHost::ClaudeDesktop),
        Err(RegisterError::Absent(_))
    ));

    let folder = home.path().join("Claude");
    std::fs::create_dir(&folder).expect("the Claude folder should be created");
    let config = folder.join("claude_desktop_config.json");
    std::fs::write(
        &config,
        r#"{"globalShortcut":"Ctrl+Space","mcpServers":{"files":{"command":"files-mcp"}}}"#,
    )
    .expect("the config should be written");
    assert!(McpHost::ClaudeDesktop.is_present());

    let registered = registration
        .register(McpHost::ClaudeDesktop)
        .expect("the server should be registered");
    assert_eq!(registered, Registered::Configured(vec![config.clone()]));

    let written: Value =
        serde_json::from_slice(&std::fs::read(&config).expect("the config should be readable"))
            .expect("the config should stay JSON");
    assert_eq!(written["globalShortcut"], json!("Ctrl+Space"));
    assert_eq!(
        written["mcpServers"]["files"]["command"],
        json!("files-mcp")
    );
    assert_eq!(
        written["mcpServers"]["rikka-paint"]["args"],
        json!(["--mcp"])
    );
    assert!(written["mcpServers"]["rikka-paint"]["command"].is_string());

    std::fs::write(&config, "[1, 2]").expect("the config should be written");
    assert!(matches!(
        registration.register(McpHost::ClaudeDesktop),
        Err(RegisterError::Malformed(_))
    ));
    assert_eq!(
        std::fs::read_to_string(&config).expect("the config should be readable"),
        "[1, 2]",
        "a config that is not understood is left alone"
    );

    let snippet: Value =
        serde_json::from_str(&registration.snippet()).expect("the snippet should be JSON");
    assert_eq!(
        snippet["mcpServers"]["rikka-paint"]["args"],
        json!(["--mcp"])
    );
}
