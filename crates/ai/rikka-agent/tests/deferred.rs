use rikka_agent::{
    Agent, Deferred, Function, Tool, ToolKit, ToolKitRegistry, ToolKitSet, Value, json,
};
use rikka_test_llm::{Asked, Scripted};

fn search() -> Tool {
    Tool::new("find_tool")
        .description("Reveal a tool by name")
        .string("name", "What it is called")
        .build()
        .expect("tool should be valid")
}

fn named(input: &Value) -> Result<String, String> {
    input
        .get("name")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| "no name".to_owned())
}

fn declared(request: &Asked) -> Vec<(String, bool)> {
    request.body()["tools"]
        .as_array()
        .expect("tools should be declared")
        .iter()
        .map(|tool| {
            let name = tool["name"].as_str().unwrap_or_default().to_owned();
            (name, tool["defer_loading"] == json!(true))
        })
        .collect()
}

fn pairs(listed: &[(&str, bool)]) -> Vec<(String, bool)> {
    listed
        .iter()
        .map(|(name, deferred)| ((*name).to_owned(), *deferred))
        .collect()
}

fn posing() -> Tool {
    Tool::new("Animate_Pose")
        .description("Keys a pose")
        .string("figure", "Whom to pose")
        .build()
        .expect("tool should be valid")
}

async fn answer_pose(_input: Value) -> Result<String, String> {
    Ok("posed".to_owned())
}

fn with_toolkits(script: &Scripted, deferred: &Deferred, registry: &ToolKitRegistry) -> Agent {
    let revealing = deferred.clone();

    Agent::new(script.model())
        .tool(search(), move |input: Value| {
            let revealing = revealing.clone();
            async move {
                let name = named(&input)?;
                revealing.reveal(&name);
                Ok::<_, String>(format!("{name} is declared from here on"))
            }
        })
        .deferred(deferred.clone())
        .toolkits(registry.clone())
        .build()
        .expect("agent configuration should be valid")
}

#[tokio::test]
async fn registered_tool_runs_after_reveal() {
    let script = Scripted::new();
    script
        .asks("find_tool", json!({ "name": "Animate_Pose" }))
        .asks("Animate_Pose", json!({ "figure": "Miku" }))
        .says("Posed.");

    let apps = ToolKitSet::new();
    let servers = ToolKitSet::new();
    let registry = ToolKitRegistry::new([apps, servers.clone()]);
    servers
        .replace([ToolKit::new("Animate").with_functions([Function::new(posing(), answer_pose)])]);
    let deferred = Deferred::new();

    let outcome = with_toolkits(&script, &deferred, &registry)
        .run("pose her")
        .await
        .expect("run should finish");

    assert_eq!(outcome.text(), "Posed.");
    let requests = script.requests();
    assert_eq!(
        declared(&requests[0]),
        pairs(&[("find_tool", false), ("Animate_Pose", true)])
    );
    assert_eq!(
        declared(&requests[1]),
        pairs(&[("find_tool", false), ("Animate_Pose", false)])
    );
    assert_eq!(requests.len(), 3);
}
