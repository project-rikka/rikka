use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use ade_browser::{Browser, Engine};
use ade_stage::{AgentApp, Embedding, HostedApps, Installed, OpenedApp, Stage};
use ade_tools::Machine as _;
use rikka_assist::{Effect, Kit, KitTool, Params, Prepared, ToolRegistration};
use rikka_embed::Embed;
use rikka_picture::SharedGpu;
use rikka_tool::{Function, Schema, Tool, Value};
use serde_json::json;

const PATIENCE: Duration = Duration::from_secs(20);
const APP: &str = "ADE_STAGE_TEST_APP";
const APP_TEST: &str = "an_app_offers_its_tools";
const TITLE: &str = "Sketch";
const DOCUMENT: &str = "+++\nname = \"Draw\"\n\n[params]\nshape = \"What to draw\"\n+++\n\nDraws.";

static TOOLS: [KitTool; 1] = [KitTool {
    stem: "draw",
    document: DOCUMENT,
    gist: &["shape"],
    effect: Effect::Additive,
}];

static KIT: Kit = Kit::new("Sketch")
    .about("Sketches")
    .instructions("Draw one shape at a time.")
    .tools(&TOOLS)
    .declarations(declarations);

fn declarations(prepared: &Prepared) -> rikka_assist::Result<Vec<Tool>> {
    prepared.declare(&[()], |()| Params::new().needed("shape", Schema::string()))
}

#[test]
fn an_app_offers_its_tools() {
    if std::env::var_os(APP).is_none() {
        return;
    }
    let screen = PathBuf::from(std::env::var_os("WAYLAND_DISPLAY").expect("a screen"));
    let declared = KIT.declared().expect("the kit declares its tools");
    let drawing = Function::new(declared[0].clone(), move |input: Value| {
        let on = screen.exists();
        async move { Ok::<_, String>(format!("drew {}, on a screen: {on}", input["shape"])) }
    });
    let _seat = ToolRegistration::register(
        KIT.offering(TITLE).expect("the kit prepares"),
        "Untitled",
        vec![drawing],
    )
    .expect("the tools are offered");
    loop {
        std::thread::park();
    }
}

fn installed(folder: &Path) -> Installed {
    let program = folder.join("sketch");
    let tests = std::env::current_exe().expect("the test binary");
    let script = format!(
        "#!/bin/sh\n{APP}=1 exec '{}' {APP_TEST} --exact --nocapture\n",
        tests.display()
    );
    fs::write(&program, script).expect("the app is written");
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).expect("the app is runnable");
    Installed::new([AgentApp::new(
        program,
        KIT.manifest(TITLE).expect("the kit prepares"),
    )])
}

fn stage(folder: &Path) -> Stage {
    let embedding = Embedding::new(|| {
        Embed::builder().gpu(SharedGpu {
            primary_node: None,
            render_node: None,
            texture_formats: Vec::new(),
        })
    });
    let engine = Engine::new(None, None, |builder, preferences| {
        builder.preferences(preferences)
    })
    .expect("the browser is set up");
    Stage::new(Browser::new(engine), installed(folder), embedding)
}

async fn draw(stage: &Stage, shape: &str) -> String {
    let kit = stage
        .toolkit_sets()
        .iter()
        .flat_map(|set| set.kits().to_vec())
        .find(|kit| kit.name() == KIT.name())
        .expect("the app is on the shelf");
    kit.functions()[0]
        .call(json!({ "shape": shape }))
        .await
        .expect("the app answers")
        .text()
        .to_owned()
}

fn watched(apps: &HostedApps) -> Receiver<Vec<OpenedApp>> {
    let (changed, changes) = channel();
    let watching = apps.clone();
    apps.watch(move || {
        let _ = changed.send(watching.opened());
    });
    changes
}

#[tokio::test(flavor = "multi_thread")]
async fn an_app_opens_with_its_first_call_and_again_after_it_was_closed() {
    let folder = tempfile::tempdir().expect("a folder for the app");
    let stage = stage(folder.path());
    let changes = watched(stage.apps());
    assert!(!stage.is_open(), "knowing an app opens nothing");

    assert_eq!(
        draw(&stage, "a cat").await,
        "drew \"a cat\", on a screen: true"
    );
    assert_eq!(
        draw(&stage, "a dog").await,
        "drew \"a dog\", on a screen: true"
    );
    let opened = stage.apps().opened();
    assert_eq!(opened.len(), 1, "one app serves every call");
    assert_eq!(opened[0].title, TITLE);

    stage.apps().close(opened[0].id);
    let gone =
        std::iter::from_fn(|| changes.recv_timeout(PATIENCE).ok()).any(|opened| opened.is_empty());
    assert!(gone, "the closed app leaves");

    draw(&stage, "a bird").await;
    let again = stage.apps().opened();
    assert_ne!(again[0].id, opened[0].id);
}

#[tokio::test(flavor = "multi_thread")]
async fn conversations_do_not_share_an_app() {
    let folder = tempfile::tempdir().expect("a folder for the app");
    let stage = stage(folder.path());
    draw(&stage, "a cat").await;
    let isolated = stage.isolated();
    let other = Stage::of(&*isolated).expect("a stage beside this one");
    assert!(!other.is_open());
    draw(other, "a dog").await;
    assert_ne!(
        other.apps().opened()[0].embed,
        stage.apps().opened()[0].embed
    );
}
