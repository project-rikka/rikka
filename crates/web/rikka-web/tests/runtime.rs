use std::time::Duration;

use rikka_gecko_protocol::{EmbedderMessage, Target};
use rikka_types::SCROLL_LINE;
use rikka_ui::Curve;
use rikka_ui::motion::SCROLL;
use rikka_web::{CookiePolicy, Locales, Preferences, Runtime, RuntimeEvent};
use serde_json::json;

use crate::fake::FakeGecko;
use crate::support::next_matching;

#[test]
fn runtime_commands_wait_for_hello() {
    let builder = Runtime::builder()
        .preferences(Preferences::new().cookies(CookiePolicy::RejectAll))
        .locales(Locales::new(["ja-JP"]).pages(["ja-JP", "ja", "en"]));
    let (runtime, mut gecko) = FakeGecko::start_with(builder);
    let mut events = runtime.events().expect("the first to ask takes the events");

    let early = gecko.quiet_for(Duration::from_millis(300));
    assert!(
        matches!(early.as_slice(), [EmbedderMessage::Listen(listen)]
            if listen.target == Target::Runtime
            && listen.events.iter().any(|event| event == "Rikka:Notification:Show")),
        "only the runtime's listen goes out before hello: {early:?}"
    );

    gecko.hello();
    let prefs = gecko.next_event("GeckoView:SetDefaultPrefs");
    let prefs = prefs.data.expect("preferences");
    assert_eq!(prefs["network.cookie.cookieBehavior"], json!(2));
    assert_eq!(prefs["browser.privatebrowsing.autostart"], json!(true));
    let Curve::Spring(spring) = SCROLL else {
        panic!("the toolkit scrolls on a spring");
    };
    assert_eq!(prefs["general.smoothScroll.rikka.enabled"], json!(true));
    assert_eq!(
        prefs["general.smoothScroll.rikka.stiffness"],
        json!(spring.stiffness.to_string())
    );
    assert_eq!(
        prefs["general.smoothScroll.rikka.notch"],
        json!(SCROLL_LINE.to_string())
    );
    let locale = gecko.next_event("GeckoView:SetLocale");
    let locale = locale.data.expect("a locale");
    assert_eq!(locale["requestedLocales"], json!(["ja-JP"]));
    assert_eq!(locale["acceptLanguages"], json!("ja-JP, ja, en"));

    let version = next_matching(&mut events, |event| match event {
        RuntimeEvent::Started { version } => Some(version),
        _ => None,
    });
    assert_eq!(version, "158.0");
    assert_eq!(runtime.version().as_deref(), Some("158.0"));
}

#[test]
fn rejects_mismatched_protocol() {
    let (runtime, mut gecko) = FakeGecko::start();
    let mut events = runtime.events().expect("the first to ask takes the events");
    gecko.send(&rikka_gecko_protocol::GeckoMessage::Hello(
        rikka_gecko_protocol::message::Hello {
            protocol: 99,
            version: "1.0".into(),
        },
    ));
    let protocol = next_matching(&mut events, |event| match event {
        RuntimeEvent::Incompatible { protocol } => Some(protocol),
        _ => None,
    });
    assert_eq!(protocol, 99);
    assert!(!runtime.is_running());
}
