mod support;

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

use futures_channel::mpsc::UnboundedReceiver;
use rikka_picture::{SharedGpu, Tick};
use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::{Color, Modifiers, Point, PointerButton, Size};
use rikka_ui::{Element, Event as UiEvent, Rendering, State, Styled, TypedUi, Ui};
use rikka_ui_host::Resources;
use rikka_web::{
    ChosenWith, DownloadState, DropdownItem, Event, InjectAt, Load, MessageHandler, PageState,
    Popup, Preferences, Prompt, Restyler, Runtime, RuntimeBuilder, RuntimeEvent, Session,
    SessionSettings, SystemAppearance, SystemColors, UserContent, UserScript, UserStyle, World,
    web_view,
};
use serde_json::json;

use crate::support::{block_on, next, next_matching, next_matching_within};

const STARTUP: Duration = Duration::from_secs(45);
const FRAME: Duration = Duration::from_millis(16);
struct Engine {
    runtime: Option<Runtime>,
    events: UnboundedReceiver<RuntimeEvent>,
}

impl std::ops::Deref for Engine {
    type Target = Runtime;

    fn deref(&self) -> &Runtime {
        self.runtime
            .as_ref()
            .expect("the engine lives until it is dropped")
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.runtime.take();
        rikka_web::wait_for_closed_runtimes();
    }
}

fn opened() -> (Engine, Session, UnboundedReceiver<Event>) {
    opened_with(Preferences::new(), SessionSettings::new())
}

fn opened_with(
    preferences: Preferences,
    settings: SessionSettings,
) -> (Engine, Session, UnboundedReceiver<Event>) {
    opened_by(Runtime::builder().preferences(preferences), settings)
}

fn opened_by(
    builder: RuntimeBuilder,
    settings: SessionSettings,
) -> (Engine, Session, UnboundedReceiver<Event>) {
    let runtime = builder.start().expect("the installed engine starts");
    let mut runtime_events = runtime.events().expect("the first to ask takes the events");
    next_matching_within(STARTUP, &mut runtime_events, |event| match event {
        RuntimeEvent::Started { .. } => Some(()),
        RuntimeEvent::Exited(exit) => panic!("the engine exited: {exit:?}"),
        _ => None,
    });
    let session = runtime.session(settings).expect("a session opens");
    let events = session.events().expect("the first to ask takes the events");
    let engine = Engine {
        runtime: Some(runtime),
        events: runtime_events,
    };
    (engine, session, events)
}

fn loaded(session: &Session, events: &mut UnboundedReceiver<Event>, load: Load) {
    session.load(load);
    let success = next_matching(events, |event| match event {
        Event::PageStopped { success } => Some(success),
        _ => None,
    });
    assert!(success, "the page loads");
}

fn served(response: impl AsRef<[u8]> + Send + 'static) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a local port");
    let address = listener.local_addr().expect("a local address");
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            while reader.read_line(&mut line).is_ok_and(|read| read > 2) {
                line.clear();
            }
            let _ = stream.write_all(response.as_ref());
        }
    });
    format!("http://{address}/")
}

fn until_page(
    session: &Session,
    events: &mut UnboundedReceiver<Event>,
    settled: impl Fn(&PageState) -> bool,
) {
    while !settled(&session.page()) {
        if let Event::Closed(reason) = next(events) {
            panic!("the session went away: {reason:?}");
        }
    }
}

#[test]
fn page_loads_and_runs_scripts_in_both_worlds() {
    let (_runtime, session, mut events) = opened();
    session.load(Load::html("<title>Rikka</title><p id=greeting>hello</p>"));
    let success = next_matching(&mut events, |event| match event {
        Event::PageStopped { success } => Some(success),
        _ => None,
    });
    assert!(success, "the page loads");
    until_page(&session, &mut events, |page| page.title == "Rikka");

    let sum = block_on(session.evaluate("1 + 2", &World::Page)).expect("a page script runs");
    assert_eq!(sum, json!(3));
    let text = block_on(session.evaluate(
        "document.getElementById('greeting').textContent",
        &World::isolated("rikka-machine"),
    ))
    .expect("an isolated script reads the page");
    assert_eq!(text, json!("hello"));
}

#[test]
fn replying_handler_answers_page() {
    let (_runtime, session, mut events) = opened();
    session.set_user_content(
        UserContent::new()
            .handler(MessageHandler::new("probe").with_replies())
            .script(
                UserScript::new(
                    "ask",
                    "window.rikka.messageHandlers.probe.postMessage({n: 2}).then(answer => { document.title = String(answer.doubled); });",
                )
                .inject_at(InjectAt::End),
            ),
    );
    session.load(Load::html("<p>probe</p>"));
    let message = next_matching(&mut events, |event| match event {
        Event::ScriptMessage(message) => Some(message),
        _ => None,
    });
    assert_eq!(message.name, "probe");
    assert_eq!(message.body, json!({"n": 2}));
    message
        .reply
        .expect("the handler replies")
        .send(json!({"doubled": 4}));
    until_page(&session, &mut events, |page| page.title == "4");
}

fn computed(session: &Session, script: &str) -> String {
    match block_on(session.evaluate(script, &World::Page)).expect("a page script runs") {
        serde_json::Value::String(value) => value,
        other => panic!("{script} gave {other}"),
    }
}

const PROBE_COLOR: &str = "getComputedStyle(document.getElementById('probe')).color";
const PROBE_BACKGROUND: &str = "getComputedStyle(document.getElementById('probe')).backgroundColor";

#[test]
fn user_styles_reach_open_documents() {
    let (_runtime, session, mut events) = opened();
    loaded(&session, &mut events, Load::html("<p id=probe>styled</p>"));
    let unstyled = computed(&session, PROBE_COLOR);
    session.set_user_content(
        UserContent::new().style(UserStyle::new("tint", "#probe { color: rgb(1, 2, 3) }")),
    );
    assert_eq!(computed(&session, PROBE_COLOR), "rgb(1, 2, 3)");
    session.set_user_content(UserContent::new());
    assert_eq!(computed(&session, PROBE_COLOR), unstyled);
}

fn system_colors(canvas: Color, link: Color) -> SystemColors {
    let gray = Color::hex(0x808080);
    SystemColors {
        canvas,
        canvas_text: gray,
        field: gray,
        field_text: gray,
        button: gray,
        button_text: gray,
        button_border: gray,
        button_hover: gray,
        button_active: gray,
        gray_text: gray,
        accent: link,
        accent_text: gray,
        highlight: gray,
        highlight_text: gray,
        link,
        visited_link: link,
        mark: gray,
        mark_text: gray,
        scrollbar: gray,
        scrollbar_thumb: gray,
        scrollbar_thumb_hover: gray,
    }
}

#[test]
fn system_colors_follow_the_embedder() {
    let appearance = SystemAppearance {
        dark: true,
        colors: Some(system_colors(Color::hex(0x102030), Color::hex(0x405060))),
    };
    let preferences = Preferences::new().system_appearance(&appearance);
    let (runtime, session, mut events) = opened_with(preferences, SessionSettings::new());
    loaded(
        &session,
        &mut events,
        Load::html(
            "<meta name=color-scheme content=dark><p id=probe style='background: Canvas; color: LinkText'>colors</p>",
        ),
    );
    assert_eq!(computed(&session, PROBE_BACKGROUND), "rgb(16, 32, 48)");
    assert_eq!(computed(&session, PROBE_COLOR), "rgb(64, 80, 96)");
    let dark = block_on(session.evaluate(
        "matchMedia('(prefers-color-scheme: dark)').matches",
        &World::Page,
    ))
    .expect("a page script runs");
    assert_eq!(dark, json!(true));

    runtime.set_preferences(&Preferences::new().system_appearance(&SystemAppearance {
        dark: true,
        colors: None,
    }));
    let after_frames = format!(
        "new Promise(done => requestAnimationFrame(() => requestAnimationFrame(() => done({PROBE_BACKGROUND}))))"
    );
    assert_ne!(computed(&session, &after_frames), "rgb(16, 32, 48)");
}

#[test]
fn light_system_colors_leave_dark_pages_alone() {
    let appearance = SystemAppearance {
        dark: false,
        colors: Some(system_colors(Color::hex(0xf0e0d0), Color::hex(0x405060))),
    };
    let preferences = Preferences::new().system_appearance(&appearance);
    let (_runtime, session, mut events) = opened_with(preferences, SessionSettings::new());
    loaded(
        &session,
        &mut events,
        Load::html(
            "<meta name=color-scheme content=light><p id=probe style='background: Canvas'>light</p>",
        ),
    );
    assert_eq!(computed(&session, PROBE_BACKGROUND), "rgb(240, 224, 208)");
    loaded(
        &session,
        &mut events,
        Load::html(
            "<meta name=color-scheme content=dark><p id=probe style='background: Canvas'>dark</p>",
        ),
    );
    assert_ne!(computed(&session, PROBE_BACKGROUND), "rgb(240, 224, 208)");
}

const RESTYLER: &str = r#"(host => {
  let sheet = null;
  const apply = options => {
    sheet?.remove();
    sheet = options ? host.addSheet(`#probe { color: ${options.color} }`, "user") : null;
  };
  apply(host.options);
  return { update: apply, stop: () => apply(null), sheetChanged() {}, sheetRemoved() {} };
})"#;

fn restyler(color: &str) -> Restyler {
    Restyler::new(RESTYLER)
        .with_options(&json!({ "color": color }))
        .expect("options serialize")
}

#[test]
fn restyler_follows_its_options_in_open_documents() {
    let builder = Runtime::builder().restyler(Some(restyler("rgb(1, 2, 3)")));
    let (runtime, session, mut events) = opened_by(builder, SessionSettings::new());
    loaded(
        &session,
        &mut events,
        Load::html("<p id=probe>restyled</p>"),
    );
    assert_eq!(computed(&session, PROBE_COLOR), "rgb(1, 2, 3)");

    runtime.set_restyler(Some(&restyler("rgb(4, 5, 6)")));
    assert_eq!(computed(&session, PROBE_COLOR), "rgb(4, 5, 6)");

    runtime.set_restyler(None);
    assert_ne!(computed(&session, PROBE_COLOR), "rgb(4, 5, 6)");
}

#[test]
fn window_open_distinguishes_popups_and_tabs() {
    let preferences = Preferences::new().set("dom.disable_open_during_load", false);
    let (_runtime, session, mut events) = opened_with(preferences, SessionSettings::new());
    loaded(&session, &mut events, Load::html("<p>opener</p>"));
    for (features, popup) in [
        (
            "popup,width=400,height=300",
            Some(Popup {
                width: Some(400),
                height: Some(300),
            }),
        ),
        ("", None),
    ] {
        let script = format!(
            "setTimeout(() => window.open('https://rikka.test/opened', '_blank', '{features}')); true"
        );
        block_on(session.evaluate(&script, &World::Page)).expect("a page script runs");
        let request = next_matching(&mut events, |event| match event {
            Event::NewSession(request) => Some(request),
            _ => None,
        });
        assert_eq!(request.popup, popup, "{features}");
        request.deny();
    }
}

#[test]
fn save_link_prompts_and_writes_file() {
    let page = served(
        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: 4\r\nConnection: close\r\n\r\nrikk",
    );
    let target = std::env::temp_dir().join(format!("rikka-web-save-{}", std::process::id()));
    let (mut engine, session, mut events) = opened();
    loaded(&session, &mut events, Load::html("<p>save</p>"));
    let saving = std::thread::spawn({
        let session = session.clone();
        let file = format!("{page}file.bin");
        move || block_on(session.download(file))
    });
    let request = next_matching(&mut events, |event| match event {
        Event::Download(request) => Some(request),
        _ => None,
    });
    assert_eq!(request.reason, rikka_web::DownloadReason::Save);
    assert_eq!(request.filename, "file.bin");
    request.save_to(&target).expect("an absolute path");
    saving
        .join()
        .expect("the saving thread")
        .expect("the download starts");
    next_matching(&mut engine.events, |event| match event {
        RuntimeEvent::Download(download)
            if download.path == target && download.state == DownloadState::Finished =>
        {
            Some(())
        }
        _ => None,
    });
    assert_eq!(
        std::fs::read(&target).expect("the saved file"),
        b"rikk",
        "the saved file holds the body"
    );
    std::fs::remove_file(&target).expect("the saved file");
}

#[test]
fn navigating_to_attachment_downloads_it() {
    const LENGTH: usize = 4 << 20;
    let body: Vec<u8> = (0..LENGTH).map(|index| (index % 251) as u8).collect();
    let mut response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\nContent-Disposition: attachment; filename=\"archive.zip\"\r\nContent-Length: {LENGTH}\r\nConnection: close\r\n\r\n"
    )
    .into_bytes();
    response.extend_from_slice(&body);
    let page = served(response);
    let target =
        std::env::temp_dir().join(format!("rikka-web-attachment-{}.zip", std::process::id()));
    let (mut engine, session, mut events) = opened();
    loaded(&session, &mut events, Load::html("<p>download</p>"));
    session.load(Load::uri(format!("{page}archive.zip")));
    let request = next_matching(&mut events, |event| match event {
        Event::Download(request) => Some(request),
        Event::Prompt(Prompt::Alert(alert)) => panic!("the engine alerted: {:?}", alert.message),
        _ => None,
    });
    assert_eq!(request.filename, "archive.zip");
    request.save_to(&target).expect("an absolute path");
    let download = next_matching(&mut engine.events, |event| match event {
        RuntimeEvent::Download(download)
            if download.path == target
                && matches!(
                    download.state,
                    DownloadState::Finished | DownloadState::Failed
                ) =>
        {
            Some(download)
        }
        _ => None,
    });
    assert_eq!(
        download.state,
        DownloadState::Finished,
        "{:?}",
        download.error
    );
    assert_eq!(std::fs::read(&target).expect("the saved file"), body);
    std::fs::remove_file(&target).expect("the saved file");
}

const SELECT_AT: Point = Point::new(60.0, 27.0);

const SELECT_PAGE: &str = r#"<title>ready</title>
<select id=s style="position:fixed;left:10px;top:12px;width:200px;height:30px">
  <option>English</option><option>Deutsch</option><option>Nihongo</option>
</select>
<script>
  const seen = [];
  const note = event => {
    if (event.type === "input" || event.type === "change" || event.target.tagName === "OPTION") {
      seen.push(event.type);
      document.title = seen.join(" ") + " " + s.selectedIndex;
    }
  };
  for (const type of ["mousedown", "mouseup", "click", "input", "change"]) {
    s.addEventListener(type, note);
  }
</script>"#;

#[derive(State)]
struct Shown {
    session: Session,
}

fn shown(shown: &Shown) -> Element {
    Element::new(web_view(&shown.session).fill())
}

fn press(ui: &mut TypedUi<Shown>, at: Point) {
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
    ui.render(Rendering::new(&mut Scene::new()).with_time(Instant::now()));
}

fn dropdown(events: &mut UnboundedReceiver<Event>) -> rikka_web::Dropdown {
    next_matching(events, |event| match event {
        Event::Dropdown(dropdown) => Some(dropdown),
        Event::Prompt(Prompt::Choose(_)) => panic!("a second picker opened for the select"),
        _ => None,
    })
}

#[test]
fn select_opens_one_anchored_dropdown_and_fires_firefox_events() {
    let (_runtime, session, mut events) = opened_with(
        Preferences::new()
            .set("dom.input_events.security.minNumTicks", 0)
            .set("dom.input_events.security.minTimeElapsedInMS", 0),
        SessionSettings::new(),
    );
    loaded(&session, &mut events, Load::html(SELECT_PAGE));
    session.set_visible(true);
    let mut ui = TypedUi::new(
        Shown {
            session: session.clone(),
        },
        shown,
        Theme::dark(),
    );
    ui.set_viewport(Size::new(640.0, 480.0), 1.0);
    ui.render(Rendering::new(&mut Scene::new()).with_time(Instant::now()));

    let cases = [
        (
            ChosenWith::Pointer,
            2,
            "mousedown mouseup input change click 2",
        ),
        (ChosenWith::Keyboard, 1, "input change 1"),
    ];
    for (with, index, title) in cases {
        block_on(session.evaluate("seen.length = 0", &World::Page)).expect("a page script runs");
        press(&mut ui, SELECT_AT);
        let opened = dropdown(&mut events);
        let anchor = opened.anchor;
        assert!(
            (anchor.x() - 10.0).abs() < 1.0
                && (anchor.y() - 12.0).abs() < 1.0
                && (anchor.width() - 200.0).abs() < 1.0
                && (anchor.height() - 30.0).abs() < 1.0,
            "{anchor:?}"
        );
        let labels: Vec<&str> = opened
            .items
            .iter()
            .map(|item| match item {
                DropdownItem::Option(option) => option.label.as_str(),
                other => panic!("only options were listed: {other:?}"),
            })
            .collect();
        assert_eq!(labels, ["English", "Deutsch", "Nihongo"]);
        opened.choose(index, with);
        until_page(&session, &mut events, |page| page.title == title);
    }

    press(&mut ui, SELECT_AT);
    let opened = dropdown(&mut events);
    block_on(session.evaluate("s.blur()", &World::Page)).expect("a page script runs");
    let hidden = next_matching(&mut events, |event| match event {
        Event::DropdownHidden(id) => Some(id),
        _ => None,
    });
    assert_eq!(hidden, opened.id);
}

const PAINTED: (u8, u8, u8) = (0x33, 0x66, 0xcc);
const VIEW: Size = Size::new(320.0, 240.0);
const PAINT_PATIENCE: Duration = Duration::from_secs(20);

#[test]
fn page_reaches_host_as_dmabuf_frames() {
    let (_gpu_lock, mut renderer) = rikka_test_renderer::renderer("rikka-web-machine")
        .expect("a GPU renderer")
        .split();
    let runtime = Runtime::builder()
        .gpu(SharedGpu::from_gpu(renderer.gpu()))
        .start()
        .expect("the installed engine starts");
    let mut runtime_events = runtime.events().expect("the first to ask takes the events");
    next_matching_within(STARTUP, &mut runtime_events, |event| match event {
        RuntimeEvent::Started { .. } => Some(()),
        RuntimeEvent::Exited(exit) => panic!("the engine exited: {exit:?}"),
        _ => None,
    });
    let session = runtime
        .session(SessionSettings::new())
        .expect("a session opens");
    let mut events = session.events().expect("the first to ask takes the events");
    loaded(
        &session,
        &mut events,
        Load::html("<body style='margin:0;background:#3366cc'></body>"),
    );
    session.set_visible(true);

    let mut ui = Ui::new(
        Shown {
            session: session.clone(),
        },
        shown,
        Theme::dark(),
    );
    ui.set_viewport(VIEW, 1.0);
    let mut scene = Scene::new();
    let mut resources = Resources::new();
    let mut target = renderer
        .create_target(VIEW.width as u32, VIEW.height as u32)
        .expect("a render target");
    let mut pulses = Vec::new();
    let mut imported = false;
    let deadline = Instant::now() + PAINT_PATIENCE;
    let center = loop {
        let now = Instant::now();
        assert!(now < deadline, "the page never reached the host");
        let frame = resources.commit(renderer.as_ref());
        for texture in &frame.updated {
            scene.notify_texture_updated(*texture);
        }
        imported |= !frame.pulsed.is_empty();
        ui.images_arrived(&frame.settled, !frame.updated.is_empty() || frame.repainted);
        ui.render(
            Rendering::new(&mut scene)
                .with_time(now)
                .resolving(&mut resources),
        );
        renderer
            .draw(&mut scene, &mut target)
            .expect("the host draws");
        let tick = Tick {
            at: Instant::now(),
            period: FRAME,
        };
        ui.take_pulses(&mut pulses);
        pulses.extend(frame.pulsed.into_iter().map(|(_, pulse)| pulse));
        for pulse in pulses.drain(..) {
            pulse.beat(tick);
        }
        let pixels = renderer.read_pixels(&mut target).expect("pixels read back");
        let at = ((VIEW.height as usize / 2) * VIEW.width as usize + VIEW.width as usize / 2) * 4;
        let center = (pixels[at], pixels[at + 1], pixels[at + 2]);
        if imported && center == PAINTED {
            break center;
        }
        std::thread::sleep(FRAME);
    };
    assert_eq!(center, PAINTED);
}
