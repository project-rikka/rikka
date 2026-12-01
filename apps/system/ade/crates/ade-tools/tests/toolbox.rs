use ade_tools::{TOOL_SEARCH, Toolbox};
use rikka_agent::{ToolKit, ToolKitSet};

use crate::support::{Project, stranger};

#[test]
fn rejects_non_directory_root() {
    assert!(Toolbox::builder("/nowhere/at/all").build().is_err());
}

#[test]
fn deferred_tools_stay_available() {
    let strangers = ["mcp__github__create_issue", "mcp__linear__search"];
    let project = Project::fitted(|setup| {
        setup
            .deferred(strangers.map(|name| stranger(name, "Something somebody else wrote")))
            .tools([stranger("Skill", "Loads one of this project's skills")])
    });

    for name in strangers {
        assert!(project.toolbox().deferred().is_hidden(name), "{name}");
        assert!(project.function(name).is_some(), "{name}");
    }
    assert!(!project.toolbox().deferred().is_hidden("Skill"));
    assert!(project.function("Skill").is_some());

    let listed = project
        .toolbox()
        .searchable()
        .expect("deferred tools should be listed");
    for name in strangers {
        assert!(listed.contains(name), "{listed}");
    }
    assert!(project.declares(TOOL_SEARCH));
}

#[test]
fn connected_kits_stay_in_their_conversation() {
    let servers = ToolKitSet::new();
    let project = Project::fitted(|setup| setup.toolkit_set(servers.clone()));
    let connected = ToolKitSet::declared();
    let conversation = project
        .toolbox()
        .fresh(connected.clone())
        .expect("toolbox should open again");
    let subagent = conversation
        .for_subagent()
        .expect("subagent toolbox should open");

    connected.replace([ToolKit::new("Animate")
        .with_instructions("Read the scene first.")
        .with_functions([stranger("Animate_Pose", "Keys a pose")])]);
    servers
        .replace([ToolKit::new("linear")
            .with_functions([stranger("mcp__linear__search", "Searches issues")])]);

    let offers = |toolbox: &Toolbox, name: &str| {
        toolbox
            .toolkits()
            .is_some_and(|registry| registry.function(name).is_some())
    };
    assert!(offers(&conversation, "Animate_Pose"));
    assert!(offers(&conversation, "mcp__linear__search"));
    assert!(!offers(project.toolbox(), "Animate_Pose"));
    assert!(!offers(&subagent, "Animate_Pose"));
    assert!(offers(&subagent, "mcp__linear__search"));
}
