use std::time::{Duration, Instant};

use browser_devtools::{
    ActorEvent, Connection, Console, DisconnectedNode, Evaluation, EvaluationResult, Grip,
    Inspector, LongString, TargetForm, TargetKind, Tools, connect_tab,
};
use futures_util::StreamExt;
use rikka_picture::SharedGpu;
use rikka_renderer::Scene;
use rikka_test_renderer::TestRenderer;
use rikka_theme::Theme;
use rikka_types::{Modifiers, Point, PointerButton, Size};
use rikka_ui::{Element, Event as UiEvent, Rendering, State, Styled, TypedUi};
use rikka_web::{
    Event, Load, Preferences, Runtime, RuntimeEvent, Session, SessionSettings, web_view,
};

const PATIENCE: Duration = Duration::from_secs(30);
const STARTUP: Duration = Duration::from_secs(45);
const PAGE: &str = "<!doctype html><title>Inspected</title>\
    <body style=\"margin:0\">\
    <p id=\"greeting\" style=\"margin:0;width:200px;height:40px\">hello</p>\
    <p id=\"farewell\" style=\"margin:0;width:200px;height:40px\">bye</p>";
const GREETING_AT: Point = Point::new(20.0, 20.0);
const FAREWELL_AT: Point = Point::new(20.0, 60.0);

fn gpu() -> TestRenderer {
    let renderer =
        rikka_test_renderer::renderer("browser-devtools-test").expect("Vulkan 1.3 device");
    SharedGpu::from_gpu(renderer.gpu()).publish();
    renderer
}

fn inspect<T>(check: impl AsyncFnOnce(&mut Connection, TargetForm, &Session) -> T) -> T {
    let _gpu = gpu();
    let engine = Runtime::builder()
        .preferences(
            Preferences::new()
                .set("dom.input_events.security.minNumTicks", 0)
                .set("dom.input_events.security.minTimeElapsedInMS", 0),
        )
        .start()
        .expect("start installed engine");
    let mut started = engine.events().expect("events not yet taken");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("create tokio runtime");
    let outcome = runtime.block_on(async {
        tokio::time::timeout(STARTUP, async {
            while let Some(event) = started.next().await {
                match event {
                    RuntimeEvent::Started { .. } => return,
                    RuntimeEvent::Exited(exit) => panic!("engine exited: {exit:?}"),
                    _ => {}
                }
            }
        })
        .await
        .expect("engine started in time");
        let view = engine
            .session(SessionSettings::new())
            .expect("open session");
        load(&view).await;
        let browser_id = view.browser_id().await.expect("read the browser id");
        let mut connection =
            tokio::time::timeout(PATIENCE, connect_tab(engine.clone(), browser_id))
                .await
                .expect("connected in time")
                .expect("connect to the page");
        let watching = connection.watcher.watch_targets(TargetKind::Frame);
        let packet = next_event(&mut connection, |event| {
            event.kind == "target-available-form"
        })
        .await;
        watching.await.expect("watch frame targets");
        let target = packet
            .get("target")
            .and_then(TargetForm::from_value)
            .expect("a frame target form");
        check(&mut connection, target, &view).await
    });
    drop(started);
    drop(engine);
    rikka_web::wait_for_closed_runtimes();
    outcome
}

async fn load(view: &Session) {
    let mut events = view.events().expect("events not yet taken");
    view.load(Load::html(PAGE));
    tokio::time::timeout(PATIENCE, async {
        while let Some(event) = events.next().await {
            match event {
                Event::PageStopped { success: true } => return,
                Event::PageStopped { success: false } => panic!("page load failed"),
                Event::Closed(reason) => panic!("session closed: {reason:?}"),
                _ => {}
            }
        }
        panic!("page events ended before load");
    })
    .await
    .expect("page loaded in time");
}

async fn next_event(
    connection: &mut Connection,
    wanted: impl Fn(&ActorEvent) -> bool,
) -> serde_json::Value {
    tokio::time::timeout(PATIENCE, async {
        while let Some(event) = connection.events.next().await {
            if wanted(&event) {
                return event.packet;
            }
        }
        panic!("devtools events ended");
    })
    .await
    .expect("event arrived in time")
}

#[derive(State)]
struct Shown {
    view: Session,
}

fn shown(shown: &Shown) -> Element {
    Element::new(web_view(&shown.view).fill())
}

fn mounted(view: &Session) -> TypedUi<Shown> {
    view.set_visible(true);
    let mut ui = TypedUi::new(Shown { view: view.clone() }, shown, Theme::dark());
    ui.set_viewport(Size::new(640.0, 480.0), 1.0);
    rendered(&mut ui);
    ui
}

fn rendered(ui: &mut TypedUi<Shown>) {
    ui.render(Rendering::new(&mut Scene::new()).with_time(Instant::now()));
}

fn hover(ui: &mut TypedUi<Shown>, at: Point) {
    ui.handle_event(UiEvent::PointerMoved(at));
    rendered(ui);
}

fn click(ui: &mut TypedUi<Shown>, at: Point) {
    let (button, modifiers, position) = (PointerButton::Primary, Modifiers::NONE, at);
    ui.handle_event(UiEvent::PointerMoved(at));
    ui.handle_event(UiEvent::PointerPressed {
        position,
        button,
        modifiers,
    });
    ui.handle_event(UiEvent::PointerReleased {
        position,
        button,
        modifiers,
    });
    rendered(ui);
}

fn element_id(packet: &serde_json::Value) -> String {
    let found: DisconnectedNode =
        serde_json::from_value(packet.get("node").cloned().expect("a node"))
            .unwrap_or_else(|error| panic!("{error}: {packet}"));
    found
        .node
        .attrs
        .iter()
        .find(|attribute| attribute.name == "id")
        .map(|attribute| attribute.value.clone())
        .unwrap_or_default()
}

#[test]
fn page_target_describes_the_inspected_document() {
    let target = inspect(async |_, target, _| target);
    assert!(target.is_top_level);
    assert_eq!(target.title, "Inspected");
    assert!(target.scoped("consoleActor").is_some());
    assert!(target.scoped("inspectorActor").is_some());
    assert!(target.scoped("threadActor").is_some());
}

#[test]
fn console_evaluates_in_the_page() {
    let result = inspect(async |connection, target, _| {
        let console = Console::new(
            &connection.client,
            target.scoped("consoleActor").expect("console actor"),
        );
        let evaluation = Evaluation {
            text: "document.getElementById('greeting').textContent".to_owned(),
            ..Evaluation::default()
        };
        let id = console
            .evaluate(&evaluation)
            .await
            .expect("start the evaluation");
        let packet = next_event(connection, |event| {
            event.kind == "evaluationResult"
                && event.packet.get("resultID").and_then(|id| id.as_str()) == Some(id.as_str())
        })
        .await;
        EvaluationResult::from_packet(&packet)
    });
    assert_eq!(result.exception, None);
    assert_eq!(
        result.result,
        Grip::String(LongString::Short("hello".to_owned()))
    );
}

#[test]
fn rikka_tools_pretty_print_sources() {
    let pretty = inspect(async |connection, _, _| {
        let tools = Tools::new(
            &connection.client,
            connection
                .globals
                .rikka_tools_actor
                .clone()
                .expect("rikka tools actor"),
        );
        tools
            .pretty_print("https://example.test/app.js", "function f(){return 1}", 2)
            .await
            .expect("pretty print the source")
    });
    assert!(pretty.code.lines().count() >= 3, "{}", pretty.code);
    assert!(pretty.code.contains("\n  return 1"), "{}", pretty.code);
}

#[test]
fn picker_reports_hovered_and_clicked_elements() {
    let (hovered, picked) = inspect(async |connection, target, view| {
        let inspector = Inspector::new(
            &connection.client,
            target.scoped("inspectorActor").expect("inspector actor"),
        );
        let (walker, _) = inspector.walker().await.expect("get the walker");
        walker.pick().await.expect("start picking");
        let mut ui = mounted(view);
        hover(&mut ui, GREETING_AT);
        let hovered = next_event(connection, |event| event.kind == "pickerNodeHovered").await;
        click(&mut ui, FAREWELL_AT);
        let picked = next_event(connection, |event| event.kind == "pickerNodePicked").await;
        (element_id(&hovered), element_id(&picked))
    });
    assert_eq!(hovered, "greeting");
    assert_eq!(picked, "farewell");
}
