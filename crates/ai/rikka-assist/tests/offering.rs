use std::path::Path;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use rikka_assist::{
    Apps, Documents, Effect, Guide, HostLine, Kit, KitTool, Manifest, Offering, Opening, Params,
    Prepared, ToolRegistration,
};
use rikka_mcp::protocol::{Implementation, Tool as Offered};
use rikka_mcp::{Client, StreamLink};
use rikka_tool::{Function, Schema, Tool, ToolKit, ToolKitSet, Value, json};
use tokio::process::Command;

const PATIENCE: Duration = Duration::from_secs(10);

const RELAY_CHILD: &str = "RIKKA_ASSIST_RELAY_CHILD";

const RELAY_CHILD_TEST: &str = "offering::relay_child_serves_stdio";

const HOSTED_CHILD: &str = "RIKKA_ASSIST_HOSTED_CHILD";

const HOSTED_CHILD_TEST: &str = "offering::hosted_child_offers_a_window";

const TITLE: &str = "アニメート";

const POSE: &str =
    "+++\nname = \"Pose\"\n\n[params]\nfigure = \"Whom to pose\"\n+++\n\nKeys a pose.";

static TOOLS: [KitTool; 1] = [KitTool {
    stem: "pose",
    document: POSE,
    gist: &["figure"],
    effect: Effect::Additive,
}];

static GUIDES: [Guide; 1] = [Guide {
    topic: "poses",
    about: "how poses key",
    document: "Key contacts first, then `{{pose_tool}}` the breakdowns.",
}];

static KIT: Kit = Kit::new("Animate")
    .about("Character animation")
    .instructions("Read the scene first.")
    .tools(&TOOLS)
    .guides(&GUIDES)
    .declarations(declarations);

fn declarations(prepared: &Prepared) -> rikka_assist::Result<Vec<Tool>> {
    prepared.declare(&[()], |()| Params::new().needed("figure", Schema::string()))
}

fn posing(window: &'static str) -> Function {
    let tool = Tool::new("Pose")
        .description("Keys a pose")
        .string("figure", "Whom to pose")
        .build()
        .expect("tool should be valid");
    Function::new(tool, move |input: Value| async move {
        let figure = input["figure"].as_str().unwrap_or("nobody").to_owned();
        let window_given = input.get("window").is_some();
        Ok::<_, String>(format!(
            "{window} posed {figure}, window given: {window_given}"
        ))
    })
}

struct Dropped(Arc<AtomicBool>);

impl Drop for Dropped {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

fn named(name: &str) -> Function {
    let tool = Tool::new(name)
        .description("Does nothing")
        .build()
        .expect("tool should be valid");
    Function::new(tool, |_: Value| async { Ok::<_, String>("done") })
}

fn waiting(stopped: Arc<AtomicBool>) -> Function {
    let tool = Tool::new("Wait")
        .description("Never finishes")
        .build()
        .expect("tool should be valid");
    Function::new(tool, move |_: Value| {
        let guard = Dropped(Arc::clone(&stopped));
        async move {
            std::future::pending::<()>().await;
            drop(guard);
            Ok::<_, String>("never")
        }
    })
}

fn until<T>(what: &str, mut ready: impl FnMut() -> Option<T>) -> T {
    let started = Instant::now();
    loop {
        if let Some(ready) = ready() {
            return ready;
        }
        assert!(started.elapsed() < PATIENCE, "{what} never happened");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn kit(shelf: &ToolKitSet, tools: usize) -> Option<ToolKit> {
    shelf
        .kits()
        .iter()
        .find(|kit| kit.name() == "Animate")
        .cloned()
        .filter(|kit| kit.functions().len() == tools)
}

fn function(kit: &ToolKit, name: &str) -> Function {
    kit.functions()
        .iter()
        .find(|function| function.name() == name)
        .unwrap_or_else(|| panic!("{name} is offered"))
        .clone()
}

fn call_tool(working: &tokio::runtime::Runtime, function: &Function, input: Value) -> String {
    working
        .block_on(function.call(input))
        .expect("call should succeed")
        .text()
        .to_owned()
}

fn session(folder: &Path) {
    unsafe {
        std::env::set_var("RIKKA_SEAM_SOCKET", folder.join("seam.sock"));
    }
}

fn animate() -> Offering {
    KIT.offering(TITLE).expect("the kit should prepare")
}

#[test]
fn app_tools_target_last_used_window() {
    let folder = tempfile::tempdir().expect("session dir should be created");
    session(folder.path());
    let working = tokio::runtime::Runtime::new().expect("tokio runtime should build");

    let apps = Apps::watch();
    let connection = apps.connection();
    connection.set_kits(["animate"]);
    let shelf = connection.shelf().clone();
    let unconnected = apps.connection();
    let offering = animate;
    let stopped = Arc::new(AtomicBool::new(false));

    let dance = ToolRegistration::register(
        offering(),
        "Dance",
        vec![posing("dance"), waiting(Arc::clone(&stopped))],
    )
    .expect("tools should be offered");
    let walk = ToolRegistration::register(
        offering(),
        "Walk",
        vec![posing("walk"), waiting(Arc::clone(&stopped))],
    )
    .expect("app should offer another window");
    assert!(
        ToolRegistration::register(
            Offering::new("Paint").expect("kit name should be valid"),
            "Picture",
            Vec::new()
        )
        .is_err(),
        "one process offers one app"
    );
    assert!(
        ToolRegistration::register(offering(), "Odd", vec![named("Windows")]).is_err(),
        "the window listing keeps its name"
    );
    assert!(
        ToolRegistration::register(offering(), "Odd", vec![named("Guide")]).is_err(),
        "the reference keeps its name"
    );

    let kit_entry = until("the app arriving", || kit(&shelf, 4));
    assert_eq!(kit_entry.instructions(), "Read the scene first.");
    assert_eq!(kit_entry.description(), "Character animation");
    let pose = function(&kit_entry, "Animate_Pose");
    assert!(
        pose.tool().schema()["properties"]["window"].is_object(),
        "{}",
        pose.tool().schema()
    );

    assert_eq!(
        call_tool(&working, &pose, json!({ "figure": "Miku" })),
        "walk posed Miku, window given: false"
    );
    dance.mark_active();
    assert_eq!(
        call_tool(&working, &pose, json!({ "figure": "Miku" })),
        "dance posed Miku, window given: false"
    );
    assert_eq!(
        call_tool(
            &working,
            &pose,
            json!({ "figure": "Rin", "window": "Walk" })
        ),
        "walk posed Rin, window given: false"
    );
    assert_eq!(
        call_tool(
            &working,
            &function(&kit_entry, "Animate_Windows"),
            json!({})
        ),
        "- Dance\n- Walk"
    );
    let elsewhere = working.block_on(pose.call(json!({ "figure": "Rin", "window": "Sing" })));
    assert!(
        elsewhere
            .as_ref()
            .is_err_and(|reason| reason.contains("no window \"Sing\"")),
        "{elsewhere:?}"
    );

    let running = apps.running();
    assert_eq!(running.len(), 1);
    assert_eq!(running[0].kit(), "Animate");
    assert_eq!(running[0].title(), "アニメート");
    assert_eq!(running[0].about(), "Character animation");
    let mentions = |words: &[&str]| {
        words
            .iter()
            .map(|word| (*word).to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(apps.mentioned(&mentions(&["animate,", "nobody"])), running);
    assert_eq!(apps.mentioned(&mentions(&["アニメート、"])), running);
    assert!(
        apps.mentioned(&mentions(&["animate.rs", "animate/src"]))
            .is_empty(),
        "paths that start with a kit's name name no app"
    );
    assert!(
        unconnected.shelf().kits().is_empty(),
        "a running app stays out of conversations that never connected it"
    );
    let used = apps
        .used_tool("Animate_Pose")
        .expect("calls should be shown");
    assert_eq!(used.app(), "アニメート");
    assert_eq!(used.tool(), "Pose");
    assert_eq!(
        used.gist(&json!({ "figure": "Miku" })),
        Some("Miku".to_owned())
    );

    let wait = function(&kit_entry, "Animate_Wait");
    let gave_up = working.block_on(async {
        tokio::time::timeout(Duration::from_millis(200), wait.call(json!({}))).await
    });
    assert!(gave_up.is_err(), "the call never finishes by itself");
    until("the abandoned call stopping in the app", || {
        stopped.load(Ordering::Acquire).then_some(())
    });

    drop(dance);
    drop(walk);
    until("the app's tools leaving with its last window", || {
        shelf.kits().is_empty().then_some(())
    });
    assert!(apps.running().is_empty());
    assert!(
        apps.used_tool("Animate_Pose").is_some(),
        "calls already made still show"
    );

    let left = std::fs::read_dir(folder.path().join("assist"))
        .expect("directory should be readable")
        .flatten()
        .count();
    assert_eq!(left, 0, "the app's socket goes with its last window");
}

#[test]
fn relay_child_serves_stdio() {
    if std::env::var_os(RELAY_CHILD).is_some() {
        KIT.serve_launch(TITLE).expect("the relay should serve");
    }
}

#[test]
fn hosted_child_offers_a_window() {
    if std::env::var_os(HOSTED_CHILD).is_some() {
        let _dance = ToolRegistration::register(animate(), "Dance", vec![posing("hosted")])
            .expect("tools should be offered")
            .with_documents(|answer| answer.send(dancing()));
        let mut until_the_host_leaves = Vec::new();
        std::io::Read::read_to_end(&mut std::io::stdin(), &mut until_the_host_leaves)
            .expect("stdin should end with the host");
    }
}

fn dancing() -> Documents {
    Documents::of([(Some("/dance.ranimate".into()), false), (None, true)])
}

#[test]
fn hosted_app_opens_with_its_first_call() {
    let folder = tempfile::tempdir().expect("session dir should be created");
    session(folder.path());
    let working = tokio::runtime::Runtime::new().expect("tokio runtime should build");
    let described = serde_json::to_vec(&KIT.manifest(TITLE).expect("the kit should prepare"))
        .expect("a manifest should be written");
    let manifest: Manifest = serde_json::from_slice(&described).expect("a manifest should be read");
    assert_eq!((manifest.kit(), manifest.title()), ("Animate", TITLE));
    let apps = Apps::watch();
    apps.learn(&manifest);
    assert!(apps.used_tool("Animate_Pose").is_some());

    let opened = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&opened);
    let hosted = Arc::new(tokio::sync::Mutex::new(None));
    let children = Arc::clone(&hosted);
    let kit = manifest.toolkit(&Opening::new(move || {
        let children = Arc::clone(&children);
        let counted = Arc::clone(&counted);
        async move {
            counted.fetch_add(1, Ordering::Relaxed);
            let program = std::env::current_exe().map_err(|error| error.to_string())?;
            let mut command = std::process::Command::new(program);
            command
                .args([HOSTED_CHILD_TEST, "--exact", "--quiet", "--nocapture"])
                .env(HOSTED_CHILD, "1")
                .stdin(Stdio::piped());
            let line = HostLine::open(&mut command).map_err(|error| error.to_string())?;
            *children.lock().await = Some(command.spawn().map_err(|error| error.to_string())?);
            drop(command);
            let link = line.answered().await?;
            assert_eq!(link.documents("Animate").await, Ok(dancing()));
            Ok(link)
        }
    }));
    assert_eq!(
        call_tool(
            &working,
            &function(&kit, "Animate_Guide"),
            json!({ "topics": ["poses"] })
        ),
        "Key contacts first, then `Animate_Pose` the breakdowns."
    );
    assert_eq!(opened.load(Ordering::Relaxed), 0, "reading opens nothing");

    assert_eq!(
        call_tool(
            &working,
            &function(&kit, "Animate_Pose"),
            json!({ "figure": "Miku" })
        ),
        "hosted posed Miku, window given: false"
    );
    assert_eq!(opened.load(Ordering::Relaxed), 1);
    assert!(
        apps.running().is_empty(),
        "a hosted app stays out of the person's running apps"
    );
    let child = working.block_on(async { hosted.lock().await.take() });
    let mut child = child.expect("the app was started");
    drop(child.stdin.take());
    assert!(child.wait().expect("the app should end").success());
}

#[test]
fn relay_lists_declarations_and_forwards_calls() {
    let folder = tempfile::tempdir().expect("session dir should be created");
    session(folder.path());
    let working = tokio::runtime::Runtime::new().expect("tokio runtime should build");

    let program = std::env::current_exe().expect("the test binary should be found");
    let (client, _child) = working.block_on(async {
        let mut child = Command::new(program)
            .args([RELAY_CHILD_TEST, "--exact", "--quiet", "--nocapture"])
            .env(RELAY_CHILD, "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .expect("the relay should start");
        let input = child.stdin.take().expect("the relay should take input");
        let output = child.stdout.take().expect("the relay should give output");
        let (link, arrivals) = StreamLink::new(output, input);
        let (client, _notes) = Client::open(link, arrivals, Implementation::new("tester", "1.0"));
        (client, child)
    });

    let tools: Vec<Offered> = working.block_on(async {
        let greeting = client
            .negotiate(PATIENCE)
            .await
            .expect("the relay should be discovered");
        assert_eq!(
            greeting.server_info.map(|info| info.named().to_owned()),
            Some(String::from("アニメート"))
        );
        assert_eq!(
            greeting.instructions.as_deref(),
            Some("Read the scene first.")
        );
        client.list_all().await.expect("tools should be listed")
    });
    let names: Vec<&str> = tools.iter().map(|tool| tool.name.as_str()).collect();
    assert_eq!(names, ["Animate_Pose", "Animate_Guide", "Animate_Windows"]);
    let pose = &tools[0];
    assert_eq!(pose.title.as_deref(), Some("Pose"));
    assert!(pose.input_schema["properties"]["window"].is_object());
    let hints = pose
        .annotations
        .clone()
        .expect("the effect should be declared");
    assert_eq!(
        (
            hints.read_only_hint,
            hints.destructive_hint,
            hints.open_world_hint
        ),
        (Some(false), Some(false), Some(false))
    );
    assert_eq!(
        pose.meta.as_ref().map(|meta| meta["sh.rikka/gist"].clone()),
        Some(json!(["figure"]))
    );

    let read = |topics: Value| {
        working
            .block_on(client.call_tool("Animate_Guide", json!({ "topics": topics })))
            .expect("the relay should answer without the app")
            .into_reply()
    };
    assert_eq!(
        read(json!(["poses"])).map(|reply| reply.text().to_owned()),
        Ok("Key contacts first, then `Animate_Pose` the breakdowns.".to_owned())
    );
    assert!(read(json!(["walks"])).is_err_and(|reason| reason.contains("the topics are poses")));

    let _dance = ToolRegistration::register(animate(), "Dance", vec![posing("dance")])
        .expect("tools should be offered");
    let posed = working.block_on(async {
        client
            .call_tool("Animate_Pose", json!({ "figure": "Miku" }))
            .await
            .expect("the call should reach the app")
            .into_reply()
            .expect("the call should succeed")
    });
    assert_eq!(posed.text(), "dance posed Miku, window given: false");
}
