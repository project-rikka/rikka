mod support;

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use futures_channel::mpsc::UnboundedReceiver;
use futures_util::{FutureExt, StreamExt};
use rikka_png::{Decoder, Limits};
use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::{
    Key, KeyCode, KeyLocation, Modifiers, Point, PointerButton, SCROLL_LINE, ScrollDelta, Size,
};
use rikka_ui::{Element, Event as UiEvent, Rendering, ScrollSource, State, Styled, TypedUi};
use rikka_web::{
    Disposition, DownloadState, Event, Find, InjectAt, Load, MessageHandler, PageState, Popup,
    Preferences, Runtime, RuntimeEvent, Session, SessionSettings, UserContent, UserScript,
    UserStyle, World, web_view,
};
use serde_json::json;

use crate::support::{PATIENCE, block_on, headless, next, next_matching, next_matching_within};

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
    let runtime = Runtime::builder()
        .preferences(preferences)
        .gpu(headless())
        .start()
        .expect("the installed engine starts");
    let mut runtime_events = runtime.events().expect("the first to ask takes the events");
    next_matching_within(STARTUP, &mut runtime_events, |event| match event {
        RuntimeEvent::Started => Some(()),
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
        &World::isolated("rikka-test"),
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
    let preferences = Preferences::new().dark(true);
    let (_runtime, session, mut events) = opened_with(preferences, SessionSettings::new());
    loaded(&session, &mut events, Load::html("<p>dark</p>"));
    let dark = block_on(session.evaluate(
        "matchMedia('(prefers-color-scheme: dark)').matches",
        &World::Page,
    ))
    .expect("a page script runs");
    assert_eq!(dark, json!(true));
}

#[test]
fn window_open_distinguishes_popups_and_tabs() {
    let (_engine, session, mut events) = opened();
    let page = "<body style='margin:0' onclick='open(\"https://rikka.test/opened\", \"_blank\", event.clientY < 240 ? \"popup,width=400,height=300\" : \"\")'><div style='height:100vh'>";
    loaded(&session, &mut events, Load::html(page));
    let mut surface = Surface::new(&session);
    let popup = Disposition::Popup(Popup {
        width: 400,
        height: 300,
    });
    for (y, disposition) in [(100.0, popup), (400.0, Disposition::Tab)] {
        surface.click(Point::new(60.0, y));
        let request = next_matching(&mut events, |event| match event {
            Event::NewSession(request) => Some(request),
            _ => None,
        });
        assert_eq!(request.disposition, disposition);
        request.deny();
    }
}

#[test]
fn redirects_to_another_scheme_are_offered_as_load_requests() {
    const TARGET: &str = "rikka-test://signed-in?code=granted";
    let start = served(format!(
        "HTTP/1.1 302 Found\r\nLocation: {TARGET}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    ));
    let (_engine, session, mut events) = opened_with(
        Preferences::new(),
        SessionSettings::new().handle_load_requests(true),
    );
    session.load(Load::uri(start));
    let redirect = next_matching(&mut events, |event| match event {
        Event::LoadRequest(request) if request.uri == TARGET => Some(request),
        Event::LoadRequest(request) => {
            request.allow();
            None
        }
        _ => None,
    });
    assert!(redirect.redirect);
    redirect.deny();
}

#[test]
fn attachments_land_in_the_download_folder() {
    let page = served(
        "HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\nContent-Disposition: attachment; filename=\"archive.zip\"\r\nContent-Length: 4\r\nConnection: close\r\n\r\nrikk",
    );
    let folder = tempfile::tempdir().expect("a folder");
    let (mut engine, session, mut events) = opened_with(
        Preferences::new().download_folder(folder.path()),
        SessionSettings::new(),
    );
    loaded(&session, &mut events, Load::html("<p>download</p>"));
    session.load(page);
    let download = next_matching(&mut engine.events, |event| match event {
        RuntimeEvent::Download(download) if download.state == DownloadState::Finished => {
            Some(download)
        }
        RuntimeEvent::Download(download) => {
            assert_ne!(download.state, DownloadState::Failed);
            None
        }
        _ => None,
    });
    let path = download.path.expect("a finished download has its place");
    assert_eq!(path, folder.path().join("archive.zip"));
    assert_eq!(std::fs::read(path).expect("the saved file"), b"rikk");
}

#[test]
fn cookies_and_the_source_of_a_page_can_be_read() {
    const DOCUMENT: &str =
        "<!doctype html><title>plain</title><script>document.title = 'changed'</script>";
    let page = served(format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nSet-Cookie: seen=yes; HttpOnly\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{DOCUMENT}",
        DOCUMENT.len()
    ));
    let (_engine, session, mut events) = opened();
    loaded(&session, &mut events, Load::uri(page.clone()));
    let cookies = block_on(session.cookies(&page)).expect("the cookies are read");
    assert_eq!(cookies.len(), 1);
    assert_eq!(
        (cookies[0].name.as_str(), cookies[0].value.as_str()),
        ("seen", "yes")
    );
    assert!(cookies[0].http_only);
    let source = block_on(session.source()).expect("the source is read");
    assert_eq!(
        (source.text.as_str(), source.mime_type.as_str()),
        (DOCUMENT, "text/html")
    );
}

#[test]
fn an_unseen_page_goes_on_drawing_and_can_be_pictured() {
    let (_engine, session, mut events) = opened();
    session.draw_unseen(true);
    loaded(&session, &mut events, Load::html("<p>unseen</p>"));
    block_on(session.evaluate(
        "new Promise(done => { let left = 5; const next = () => left-- ? requestAnimationFrame(next) : done(0); next(); })",
        &World::Page,
    ))
    .expect("frames go on");
    let (devtools, _events) = block_on(session.devtools()).expect("the page is attached");
    for color in ["red", "blue"] {
        block_on(session.evaluate(
            format!("document.body.style.background = '{color}'"),
            &World::Page,
        ))
        .expect("the page is recoloured");
        let picture = block_on(devtools.call("Page.captureScreenshot", json!({ "format": "png" })))
            .expect("the page is pictured");
        assert!(
            picture["data"]
                .as_str()
                .is_some_and(|data| data.len() > 100)
        );
    }
}

#[derive(State)]
struct Shown {
    session: Session,
    #[untracked]
    least: Size,
}

fn shown(shown: &Shown) -> Element {
    let Size { width, height } = shown.least;
    Element::new(web_view(&shown.session).at_least(width, height).fill())
}

const SURFACE: Size = Size::new(640.0, 480.0);

struct Surface {
    ui: TypedUi<Shown>,
}

impl Surface {
    fn new(session: &Session) -> Surface {
        Surface::at_least(session, SURFACE)
    }

    fn at_least(session: &Session, least: Size) -> Surface {
        let mut ui = TypedUi::new(
            Shown {
                session: session.clone(),
                least,
            },
            shown,
            Theme::dark(),
        );
        ui.set_viewport(SURFACE, 1.0);
        let resized = session.evaluate(
            format!(
                "new Promise(done => {{ const settle = () => innerWidth === {} && innerHeight === {} && requestAnimationFrame(() => requestAnimationFrame(() => done(0))); addEventListener('resize', settle); settle(); }})",
                least.width, least.height
            ),
            &World::Page,
        );
        let mut surface = Surface { ui };
        surface
            .drawing_until(resized)
            .expect("the page takes the surface's size");
        surface
    }

    fn drawing_until<F: Future>(&mut self, settled: F) -> F::Output {
        let (wake, mut woken) = futures_channel::mpsc::unbounded();
        self.ui.wakes_with(Arc::new(move || {
            let _ = wake.unbounded_send(());
        }));
        let mut settled = std::pin::pin!(settled.fuse());
        block_on(async {
            loop {
                self.ui
                    .render(Rendering::new(&mut Scene::new()).with_time(Instant::now()));
                self.ui.take_pulses(&mut Vec::new());
                futures_util::select! {
                    output = settled => return output,
                    _ = woken.next() => {}
                }
            }
        })
    }

    fn until_views_shown(&mut self, count: usize) {
        let (wake, woken) = std::sync::mpsc::channel();
        self.ui.wakes_with(Arc::new(move || {
            let _ = wake.send(());
        }));
        loop {
            self.ui
                .render(Rendering::new(&mut Scene::new()).with_time(Instant::now()));
            if self.ui.dump().matches("· image").count() == count {
                return;
            }
            woken.recv_timeout(PATIENCE).expect("the engine shows it");
        }
    }

    fn press(&mut self, key: Key) {
        let code = KeyCode::from_evdev(30);
        let (location, modifiers) = (KeyLocation::Standard, Modifiers::NONE);
        self.ui.handle_event(UiEvent::KeyPressed {
            key,
            code,
            location,
            modifiers,
        });
        self.ui.handle_event(UiEvent::KeyReleased {
            key,
            code,
            location,
            modifiers,
        });
    }

    fn click(&mut self, position: Point) {
        let (button, modifiers) = (PointerButton::Primary, Modifiers::NONE);
        self.ui.handle_event(UiEvent::PointerMoved(position));
        self.ui.handle_event(UiEvent::PointerPressed {
            position,
            button,
            modifiers,
        });
        self.ui.handle_event(UiEvent::PointerReleased {
            position,
            button,
            modifiers,
        });
    }
}

#[test]
fn presses_on_the_surface_reach_the_page() {
    let (_engine, session, mut events) = opened();
    let page = "<body style='margin:0' onclick='document.title = `${event.clientX} ${event.clientY}`'><div style='height:100vh'>";
    loaded(&session, &mut events, Load::html(page));
    Surface::new(&session).click(Point::new(60.0, 27.0));
    until_page(&session, &mut events, |page| page.title == "60 27");
}

#[test]
fn pages_scroll_as_the_toolkit_does() {
    let (_engine, session, mut events) = opened();
    let page = "<body style='margin:0'><script>const landed = new Promise(done => addEventListener('scrollend', () => done(scrollY), { once: true }))</script><div style='height:20000px'>";
    loaded(&session, &mut events, Load::html(page));
    let mut surface = Surface::new(&session);

    for _ in 0..2 {
        surface.ui.handle_event(UiEvent::Scroll {
            position: Point::new(60.0, 60.0),
            delta: ScrollDelta::from_offset(Point::new(0.0, SCROLL_LINE)),
            modifiers: Modifiers::NONE,
            source: ScrollSource::Wheel,
        });
    }
    let offset = surface
        .drawing_until(session.evaluate("landed", &World::Page))
        .expect("the page scrolls");
    assert_eq!(offset.as_f64(), Some(f64::from(2.0 * SCROLL_LINE)));

    let jumped = session.evaluate(
        "new Promise(done => { const began = performance.now(); addEventListener('scrollend', () => done(performance.now() - began), { once: true }); scrollTo({ top: 10000, behavior: 'smooth' }) })",
        &World::Page,
    );
    let took = surface.drawing_until(jumped).expect("the page jumps");
    let took = took.as_f64().expect("a time");
    assert!(
        took < 1200.0,
        "Chromium's own curve takes 1500 ms, this took {took}"
    );
}

#[test]
fn a_page_stays_in_fullscreen_until_it_is_told_to_leave() {
    let (_engine, session, mut events) = opened();
    let page = "<body style='margin:0' onclick='document.documentElement.requestFullscreen()'><div style='height:100vh'>";
    loaded(&session, &mut events, Load::html(page));
    let mut surface = Surface::new(&session);
    surface.click(Point::new(60.0, 60.0));
    let mut until_fullscreen = |wanted: bool| {
        let scale = if wanted { 2.0 } else { 1.0 };
        surface.ui.set_viewport(
            Size::new(SURFACE.width * scale, SURFACE.height * scale),
            1.0,
        );
        let settled = session.evaluate(
            format!("new Promise(done => {{ const look = () => !!document.fullscreenElement === {wanted} ? done(0) : setTimeout(look, 20); look() }})"),
            &World::Page,
        );
        surface.drawing_until(settled).expect("the page answers");
        until_page(&session, &mut events, |page| page.fullscreen == wanted);
    };
    until_fullscreen(true);
    session.exit_fullscreen();
    until_fullscreen(false);
}

#[test]
fn typed_characters_arrive_whole() {
    let (_engine, session, mut events) = opened();
    let page = "<body style='margin:0'><input style='display:block;width:200px;height:40px' oninput='document.title = value'>";
    loaded(&session, &mut events, Load::html(page));
    let mut surface = Surface::new(&session);
    surface.click(Point::new(60.0, 20.0));
    surface.press(Key::Char('あ'));
    until_page(&session, &mut events, |page| page.title == "あ");
    for typed in "👩‍❤️‍👩1".chars() {
        surface.press(Key::Char(typed));
    }
    until_page(&session, &mut events, |page| page.title == "あ👩‍❤️‍👩1");
}

#[test]
fn a_page_gets_the_least_room_however_small_the_surface() {
    let (_engine, session, mut events) = opened();
    let page = "<body style='margin:0'><select style='display:block;width:400px;height:40px' onchange='document.title = value'><option>one<option>two<option>three</select><div style='height:80vh' onclick='document.title = `${event.clientX} ${event.clientY}`'>";
    loaded(&session, &mut events, Load::html(page));
    let mut surface = Surface::at_least(&session, Size::new(1280.0, 960.0));
    surface.click(Point::new(60.0, 127.0));
    until_page(&session, &mut events, |page| page.title == "120 254");
    surface.click(Point::new(60.0, 10.0));
    surface.until_views_shown(2);
    surface.click(Point::new(60.0, 50.0));
    until_page(&session, &mut events, |page| page.title == "two");
}

#[test]
fn lists_of_a_page_open_over_it() {
    let (_engine, session, mut events) = opened();
    let page = "<body style='margin:0'><select style='display:block;width:200px;height:20px' onchange='document.title = value'><option>one<option>two<option>three</select>";
    loaded(&session, &mut events, Load::html(page));
    let mut surface = Surface::new(&session);
    surface.click(Point::new(60.0, 10.0));
    surface.until_views_shown(2);
    surface.click(Point::new(60.0, 50.0));
    until_page(&session, &mut events, |page| page.title == "two");
}

#[test]
fn a_site_without_https_is_warned_about_on_its_page() {
    let preferences = Preferences::new().https_only(true);
    let (_engine, session, mut events) = opened_with(preferences, SessionSettings::new());
    session.load(Load::uri("http://rikka.test/"));
    next_matching(&mut events, |event| match event {
        Event::PageStopped { success } => Some(success),
        _ => None,
    });
    let goes_on = block_on(session.evaluate(
        "document.getElementById('proceed-button') !== null",
        &World::isolated("rikka-test"),
    ));
    assert_eq!(goes_on.expect("the engine still runs"), json!(true));
}

#[test]
fn a_search_goes_on_while_a_tab_opens_beside_it() {
    let (mut engine, session, mut events) = opened();
    loaded(&session, &mut events, Load::html("<p>one two one</p>"));
    let mut found = || {
        next_matching(&mut events, |event| match event {
            Event::Found(found) if found.complete && found.matches == 2 => Some(()),
            _ => None,
        });
    };
    session.find(Find::text("one"));
    found();
    let beside = engine
        .session(SessionSettings::new().background(true))
        .expect("a session opens");
    let mut heard = beside.events().expect("the first to ask takes the events");
    loaded(&beside, &mut heard, Load::html("<title>Beside</title>"));
    session.find(Find::text("one"));
    found();
    while let Ok(event) = engine.events.try_recv() {
        assert!(!matches!(event, RuntimeEvent::Exited(_)), "{event:?}");
    }
}

#[test]
fn pages_are_not_offered_windows_the_engine_cannot_open() {
    let (_engine, session, mut events) = opened();
    let page = served("HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello");
    loaded(&session, &mut events, Load::uri(page));
    let offered = block_on(session.evaluate(
        "[isSecureContext, 'documentPictureInPicture' in window]",
        &World::Page,
    ));
    assert_eq!(offered.expect("the page answers"), json!([true, false]));
}

const PDF_OF_ONE_RED_PAGE: &str = "%PDF-1.4
1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj
2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj
3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 400 400]/Contents 4 0 R/Resources<<>>>>endobj
4 0 obj<</Length 25>>stream
1 0 0 rg 0 0 400 400 re f
endstream endobj
trailer<</Root 1 0 R>>
%%EOF";

#[test]
fn a_pdf_is_drawn() {
    let (_engine, session, mut events) = opened();
    let document = served(format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/pdf\r\nContent-Length: {}\r\n\r\n{PDF_OF_ONE_RED_PAGE}",
        PDF_OF_ONE_RED_PAGE.len()
    ));
    loaded(&session, &mut events, Load::uri(document));
    let (devtools, _events) = block_on(session.devtools()).expect("the page is attached");
    let asked = Instant::now();
    let middle = json!({
        "format": "png",
        "clip": { "x": 780, "y": 300, "width": 1, "height": 1, "scale": 1 },
    });
    loop {
        let picture = block_on(devtools.call("Page.captureScreenshot", middle.clone()))
            .expect("the page is pictured");
        let encoded = picture["data"].as_str().expect("a picture");
        let encoded = BASE64_STANDARD.decode(encoded).expect("base64");
        let decoded = Decoder::new()
            .decode(&encoded, &Limits::UNLIMITED)
            .expect("a PNG");
        if decoded.picture.samples.as_bytes().starts_with(&[255, 0, 0]) {
            return;
        }
        assert!(asked.elapsed() < PATIENCE, "the document stays undrawn");
    }
}
