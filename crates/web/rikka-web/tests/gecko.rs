mod support;

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

use futures_channel::mpsc::UnboundedReceiver;
use futures_util::StreamExt;
use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::{Modifiers, Point, PointerButton, Size};
use rikka_ui::{Element, Event as UiEvent, Rendering, State, Styled, TypedUi};
use rikka_web::{
    ChosenWith, DownloadState, DropdownItem, Event, InjectAt, Load, MessageHandler, PageState,
    Popup, Preferences, Prompt, Runtime, RuntimeBuilder, RuntimeEvent, Session, SessionSettings,
    SnapshotRegion, UserContent, UserScript, UserStyle, World, web_view,
};
use serde_json::json;

use crate::support::{
    block_on, block_on_within, headless, next, next_matching, next_matching_within,
};

const STARTUP: Duration = Duration::from_secs(45);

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
    let runtime = builder
        .gpu(headless())
        .start()
        .expect("the installed engine starts");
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
        &World::isolated("rikka-gecko-test"),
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

#[test]
fn system_dark_theme_reaches_pages() {
    let preferences = Preferences::new().system_uses_dark_theme(true);
    let (_runtime, session, mut events) = opened_with(preferences, SessionSettings::new());
    loaded(&session, &mut events, Load::html("<p>dark</p>"));
    let dark = block_on(session.evaluate(
        "matchMedia('(prefers-color-scheme: dark)').matches",
        &World::Page,
    ))
    .expect("a page script runs");
    assert_eq!(dark, json!(true));
}

const TALL_LIGHT_PAGE: &str = "<meta name=color-scheme content=light><body style='margin: 0; height: 4000px; background: white'>";
const THUMB_FROM_RIGHT: u32 = 6;
const THUMB_FROM_TOP: u32 = 20;
const PAGE_WHITE_MARGIN: u8 = 230;

#[test]
fn unthemed_scrollbar_thumb_stands_out_from_a_white_page() {
    let preferences = Preferences::new().set("ui.useOverlayScrollbars", 0);
    let settings = SessionSettings::new().size(400, 300);
    let (_runtime, session, mut events) = opened_with(preferences, settings);
    loaded(&session, &mut events, Load::html(TALL_LIGHT_PAGE));

    let snapshot = block_on(session.snapshot(SnapshotRegion::Visible, Some(1.0)))
        .expect("the page draws a snapshot");
    let mut pixels = Vec::new();
    let (width, _) = rikka_png::Decoder::new()
        .rgba8(&snapshot.png, &rikka_png::Limits::UNLIMITED, &mut pixels)
        .expect("the snapshot is a PNG");
    let at = ((THUMB_FROM_TOP * width + width - THUMB_FROM_RIGHT) * 4) as usize;
    let thumb = &pixels[at..at + 3];
    assert!(
        thumb.iter().all(|&channel| channel < PAGE_WHITE_MARGIN),
        "the thumb blends into the page: {thumb:?}"
    );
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
fn redirects_to_another_scheme_are_offered_as_load_requests() {
    const TARGET: &str = "rikka-test://signed-in?code=granted";
    let start = served(format!(
        "HTTP/1.1 302 Found\r\nLocation: {TARGET}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    ));
    let (_runtime, session, mut events) = opened_with(
        Preferences::new(),
        SessionSettings::new().handle_load_requests(true),
    );
    session.load(Load::uri(start));
    let mut seen = Vec::new();
    let watched = async {
        loop {
            match events.next().await {
                Some(Event::LoadRequest(request)) if request.uri == TARGET => {
                    request.deny();
                    return true;
                }
                Some(Event::LoadRequest(request)) => {
                    seen.push(format!("request {}", request.uri));
                    request.allow();
                }
                Some(Event::LoadError(error)) => {
                    seen.push(format!("error {:?} {:?}", error.uri, error.error));
                    error.show_nothing();
                }
                Some(Event::Prompt(prompt)) => seen.push(format!("prompt {prompt:?}")),
                Some(Event::PageStarted(uri)) => seen.push(format!("started {uri}")),
                Some(Event::PageStopped { success }) => seen.push(format!("stopped {success}")),
                Some(_) => {}
                None => return false,
            }
        }
    };
    let offered = block_on_within(Duration::from_secs(20), async {
        tokio::time::timeout(Duration::from_secs(15), watched)
            .await
            .unwrap_or(false)
    });
    assert!(offered, "the redirect target is offered, saw {seen:?}");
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
