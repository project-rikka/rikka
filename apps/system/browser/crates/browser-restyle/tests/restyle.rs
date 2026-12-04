use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::time::Duration;

use futures_channel::mpsc::UnboundedReceiver;
use futures_util::StreamExt;
use rikka_theme::{Theme, builtin_themes};
use rikka_types::Color;
use rikka_web::{
    Event, Preferences, Runtime, RuntimeEvent, Session, SessionSettings, SnapshotRegion, World,
};
use serde_json::Value;

const STARTUP: Duration = Duration::from_secs(45);
const PATIENCE: Duration = Duration::from_secs(15);
const VIEW: (u32, u32) = (800, 600);
const CLOSE: u8 = 3;

struct Engine {
    runtime: Option<Runtime>,
    _events: UnboundedReceiver<RuntimeEvent>,
}

impl Engine {
    fn start(theme: &Theme, exceptions: &[String]) -> Engine {
        let preferences =
            Preferences::new().system_appearance(&browser_restyle::system_appearance(theme, true));
        let restyler =
            browser_restyle::restyler(theme, exceptions).expect("the page theme serializes");
        let runtime = Runtime::builder()
            .preferences(preferences)
            .restyler(Some(restyler))
            .start()
            .expect("the installed engine starts");
        let mut events = runtime.events().expect("the first to ask takes the events");
        block_on(STARTUP, async {
            while let Some(event) = events.next().await {
                match event {
                    RuntimeEvent::Started { .. } => return,
                    RuntimeEvent::Exited(exit) => panic!("the engine exited: {exit:?}"),
                    _ => {}
                }
            }
            panic!("the engine events ended");
        });
        Engine {
            runtime: Some(runtime),
            _events: events,
        }
    }

    fn runtime(&self) -> &Runtime {
        self.runtime
            .as_ref()
            .expect("the engine lives until it is dropped")
    }

    fn retheme(&self, theme: &Theme) {
        let runtime = self.runtime();
        runtime.set_preferences(
            &Preferences::new().system_appearance(&browser_restyle::system_appearance(theme, true)),
        );
        runtime.set_restyler(Some(
            &browser_restyle::restyler(theme, &[]).expect("the page theme serializes"),
        ));
    }

    fn open(&self, url: &str) -> Session {
        let session = self
            .runtime()
            .session(SessionSettings::new().size(VIEW.0, VIEW.1))
            .expect("a session opens");
        let mut events = session.events().expect("the first to ask takes the events");
        session.load(url.to_owned());
        block_on(PATIENCE, async {
            while let Some(event) = events.next().await {
                match event {
                    Event::PageStopped { success } if session.page().uri != "about:blank" => {
                        assert!(success, "{url} loads");
                        return;
                    }
                    Event::LoadError(failure) => panic!("{url} failed: {:?}", failure.error),
                    _ => {}
                }
            }
            panic!("the session events ended");
        });
        session
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.runtime.take();
        rikka_web::wait_for_closed_runtimes();
    }
}

fn block_on<F: Future>(within: Duration, future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("a runtime for the test")
        .block_on(async { tokio::time::timeout(within, future).await })
        .expect("the engine answers in time")
}

fn serve(pages: HashMap<&'static str, (&'static str, String)>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a local port");
    let port = listener.local_addr().expect("a local address").port();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(&stream);
            let mut request = String::new();
            if reader.read_line(&mut request).is_err() {
                continue;
            }
            let mut header = String::new();
            while reader.read_line(&mut header).is_ok_and(|read| read > 2) {
                header.clear();
            }
            let path = request.split_whitespace().nth(1).unwrap_or("/");
            let reply = match pages.get(path) {
                Some((kind, body)) => format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                ),
                None => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    .to_owned(),
            };
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    port
}

fn page(body: &str) -> (&'static str, String) {
    (
        "text/html; charset=utf-8",
        format!("<!DOCTYPE html><html><head><meta charset=utf-8></head>{body}</html>"),
    )
}

fn site(body: &str) -> String {
    let port = serve(HashMap::from([("/", page(body))]));
    format!("http://127.0.0.1:{port}/")
}

fn evaluate(session: &Session, script: &str) -> Value {
    block_on(PATIENCE, session.evaluate(script, &World::Page))
        .unwrap_or_else(|error| panic!("{script} failed: {error}"))
}

fn color_at(session: &Session, query: &str, property: &str) -> Color {
    let script = format!("getComputedStyle({query}).getPropertyValue('{property}')");
    let Value::String(value) = evaluate(session, &script) else {
        panic!("{script} gave no string");
    };
    parse(&value).unwrap_or_else(|| panic!("{script} gave {value}"))
}

fn parse(text: &str) -> Option<Color> {
    let inner = text
        .trim()
        .strip_prefix("rgba(")
        .or_else(|| text.trim().strip_prefix("rgb("))?;
    let parts: Vec<f32> = inner
        .trim_end_matches(')')
        .split(|char: char| char == ',' || char == '/' || char.is_whitespace())
        .filter(|part| !part.is_empty())
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    let [r, g, b] = [parts[0], parts[1], parts[2]].map(|channel| channel.round() as u8);
    Some(Color::rgba8(
        r,
        g,
        b,
        ((parts.get(3).copied().unwrap_or(1.0)) * 255.0).round() as u8,
    ))
}

fn close(actual: Color, expected: Color) -> bool {
    actual
        .to_rgba8()
        .iter()
        .zip(expected.to_rgba8())
        .all(|(a, b)| a.abs_diff(b) <= CLOSE)
}

fn named(slug: &str) -> Theme {
    let spec = builtin_themes()
        .iter()
        .find(|spec| spec.slug == slug)
        .expect("a built-in theme");
    Theme::from_spec(spec)
}

const BODY: &str = "document.body";
const LIGHT_PAGE: &str = "<style>body { background: #ffffff; color: #1f2328 } a { color: #0969da } \
     .card { background: #f6f8fa; border: 1px solid #d0d7de }</style>\
     <body><p id=text>Text</p><a id=link href=#>Link</a><div class=card id=card>Card</div></body>";

#[test]
fn light_pages_take_a_dark_theme() {
    let theme = Theme::dark();
    let palette = theme.opaque_palette();
    let engine = Engine::start(&theme, &[]);
    let session = engine.open(&site(LIGHT_PAGE));
    let ground = color_at(&session, BODY, "background-color");
    assert!(
        close(ground, palette.background),
        "the canvas becomes the theme's: {ground:?}"
    );
    let text = color_at(&session, "document.getElementById('text')", "color");
    assert!(
        text.contrast_ratio(ground) >= 7.0,
        "body text reads: {text:?}"
    );
    let link = color_at(&session, "document.getElementById('link')", "color");
    assert!(link.contrast_ratio(ground) >= 4.5, "links read: {link:?}");
    let [r, g, b, _] = link.to_rgba8();
    assert!(
        r.max(g).max(b) - r.min(g).min(b) > 24,
        "links keep a hue: {link:?}"
    );
    let card = color_at(
        &session,
        "document.getElementById('card')",
        "background-color",
    );
    assert!(
        !close(card, ground) && card.contrast_ratio(ground) < 1.6,
        "cards stay a quiet step apart: {card:?}"
    );
}

#[test]
fn light_themes_tint_light_pages() {
    let theme = named("everforest-light");
    let engine = Engine::start(&theme, &[]);
    let session = engine.open(&site(LIGHT_PAGE));
    let ground = color_at(&session, BODY, "background-color");
    assert!(
        close(ground, theme.opaque_palette().background),
        "white becomes the theme's paper: {ground:?}"
    );
}

#[test]
fn variables_take_the_role_of_their_use() {
    let engine = Engine::start(&Theme::dark(), &[]);
    let session = engine.open(&site(
        "<style>:root { --canvas: #ffffff; --ink: #1f2328 } body { background: var(--canvas); color: var(--ink) } \
         #chip { background: var(--ink); color: var(--canvas) }</style><body><p>Text</p><span id=chip>Chip</span></body>",
    ));
    let ground = color_at(&session, BODY, "background-color");
    let ink = color_at(&session, BODY, "color");
    assert!(
        ink.contrast_ratio(ground) >= 7.0,
        "variables used as canvas and ink stay apart: {ground:?} {ink:?}"
    );
    assert!(
        ground.relative_luminance() < 0.1,
        "the canvas variable darkens: {ground:?}"
    );
    let chip_ground = color_at(
        &session,
        "document.getElementById('chip')",
        "background-color",
    );
    let chip_ink = color_at(&session, "document.getElementById('chip')", "color");
    assert!(
        chip_ink.contrast_ratio(chip_ground) >= 4.5,
        "inverted chips stay legible: {chip_ground:?} {chip_ink:?}"
    );
    let kept = evaluate(
        &session,
        "getComputedStyle(document.documentElement).getPropertyValue('--canvas').trim()",
    );
    assert_eq!(
        kept,
        Value::from("#ffffff"),
        "the page's own variables keep their values"
    );
}

#[test]
fn adaptive_pages_keep_their_own_scheme() {
    let theme = Theme::dark();
    let engine = Engine::start(&theme, &[]);
    let session = engine.open(&site(
        "<style>body { background: #ffffff; color: #000000 } \
         @media (prefers-color-scheme: dark) { body { background: #0d1117; color: #e6edf3 } }</style><body><p>Text</p></body>",
    ));
    let ground = color_at(&session, BODY, "background-color");
    assert!(
        close(ground, theme.opaque_palette().background),
        "the page's dark canvas becomes the theme's: {ground:?}"
    );
}

#[test]
fn polarity_follows_the_page_canvas_not_scheme_hints() {
    let theme = Theme::dark();
    let background = theme.opaque_palette().background;
    let engine = Engine::start(&theme, &[]);
    for body in [
        "<meta name=color-scheme content='light dark'><style>body { background: #ffffff; color: #222222 } \
         @media (prefers-color-scheme: dark) { .logo { filter: invert(1) } }</style><body><p class=logo>Logo</p></body>",
        "<style>:root { --canvas: #ffffff } body { background: var(--page, var(--canvas)); color: #24292f } \
         @media (prefers-color-scheme: dark) { :root { --canvas: #0d1117 } body { color: #e6edf3 } }</style><body><p>Text</p></body>",
    ] {
        let session = engine.open(&site(body));
        let ground = color_at(&session, BODY, "background-color");
        assert!(
            close(ground, background),
            "the canvas becomes the theme's: {ground:?}"
        );
        let ink = color_at(&session, BODY, "color");
        assert!(
            ink.contrast_ratio(ground) >= 7.0,
            "the text stays readable: {ink:?}"
        );
    }
}

#[test]
fn late_rules_inline_styles_and_shadow_roots_are_restyled() {
    let theme = Theme::dark();
    let background = theme.opaque_palette().background;
    let engine = Engine::start(&theme, &[]);
    let session = engine.open(&site(
        "<body><div id=late>Late</div><div id=inline style='background: #ffffff'>Inline</div><div id=host></div>\
         <script>const style = document.createElement('style'); document.head.append(style); \
         style.sheet.insertRule('#late { background: #ffffff }'); \
         document.getElementById('host').attachShadow({ mode: 'open' }).innerHTML = \
         '<style>p { background: #ffffff }</style><p id=inner>Inner</p>';</script></body>",
    ));
    for query in [
        "document.getElementById('late')",
        "document.getElementById('inline')",
        "document.getElementById('host').shadowRoot.getElementById('inner')",
    ] {
        let ground = color_at(&session, query, "background-color");
        assert!(close(ground, background), "{query} is restyled: {ground:?}");
    }
}

#[test]
fn cross_origin_sheets_are_restyled() {
    let theme = Theme::dark();
    let sheet = serve(HashMap::from([(
        "/theme.css",
        ("text/css", "#remote { background: #ffffff }".to_owned()),
    )]));
    let engine = Engine::start(&theme, &[]);
    let session = engine.open(&site(&format!(
        "<link rel=stylesheet href='http://localhost:{sheet}/theme.css'><body><div id=remote>Remote</div></body>"
    )));
    let ground = color_at(
        &session,
        "document.getElementById('remote')",
        "background-color",
    );
    assert!(
        close(ground, theme.opaque_palette().background),
        "the remote rule is restyled: {ground:?}"
    );
}

#[test]
fn theme_changes_reach_open_pages_and_leave_cleanly() {
    let engine = Engine::start(&Theme::dark(), &[]);
    let session = engine.open(&site(LIGHT_PAGE));
    let light = Theme::light();
    engine.retheme(&light);
    let ground = color_at(&session, BODY, "background-color");
    assert!(
        close(ground, light.opaque_palette().background),
        "the page follows the new theme: {ground:?}"
    );
    engine.runtime().set_restyler(None);
    let ground = color_at(&session, BODY, "background-color");
    assert!(
        close(ground, Color::hex(0xffffff)),
        "the page's own colours come back: {ground:?}"
    );
}

#[test]
fn excepted_sites_keep_their_colours_in_every_frame() {
    let frame = serve(HashMap::from([(
        "/frame",
        page("<style>body { background: #ffffff; margin: 0 }</style><body></body>"),
    )]));
    let engine = Engine::start(&Theme::dark(), &["127.0.0.1".to_owned()]);
    let session = engine.open(&site(&format!(
        "<style>body {{ background: #ffffff; margin: 0 }} iframe {{ border: 0; width: 400px; height: 300px }}</style>\
         <body><iframe src='http://localhost:{frame}/frame'></iframe></body>"
    )));
    let ground = color_at(&session, BODY, "background-color");
    assert!(
        close(ground, Color::hex(0xffffff)),
        "the excepted page keeps its canvas: {ground:?}"
    );
    let snapshot = block_on(
        PATIENCE,
        session.snapshot(SnapshotRegion::Visible, Some(1.0)),
    )
    .expect("a snapshot");
    let image = rikka_image::read(&snapshot.png)
        .decode()
        .expect("the snapshot decodes");
    let pixels = image.rgba8();
    let at = ((150 * snapshot.width + 200) * 4) as usize;
    let inside = Color::rgba8(pixels[at], pixels[at + 1], pixels[at + 2], 255);
    assert!(
        close(inside, Color::hex(0xffffff)),
        "a frame of another site inside it is left alone too: {inside:?}"
    );
}
