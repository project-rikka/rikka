use std::time::Duration;

use rikka_gecko_protocol::{EmbedderMessage, Target};
use rikka_web::{
    CloseReason, Error, Event, Find, Load, SessionSettings, Trust, UserContent, UserScript,
};
use serde_json::json;

use crate::fake::FakeGecko;
use crate::support::{block_on, next_matching};

#[test]
fn window_commands_wait_for_ready_in_order() {
    let (runtime, mut gecko) = FakeGecko::started();
    let session = runtime
        .session(SessionSettings::new())
        .expect("a session opens");
    let window = gecko.opened();

    session.set_user_content(UserContent::new().script(UserScript::new("probe", "1")));
    session.load(Load::uri("https://rikka.test/"));
    let early = gecko.quiet_for(Duration::from_millis(300));
    assert!(
        early.iter().all(|message| !matches!(message,
            EmbedderMessage::Event(event) if event.target != Target::Runtime)),
        "nothing reaches the window before it is ready: {early:?}"
    );

    gecko.ready(&window);
    let first = gecko.receive_until(|message| match message {
        EmbedderMessage::Event(event) if event.target != Target::Runtime => Some(event),
        _ => None,
    });
    assert_eq!(first.event, "Rikka:UserContent:Set");
    assert_eq!(first.target, Target::Window(window.clone()));
    let second = gecko.receive_until(|message| match message {
        EmbedderMessage::Event(event) => Some(event),
        _ => None,
    });
    assert_eq!(second.event, "GeckoView:LoadUri");
    assert_eq!(
        second.data.expect("a load")["uri"],
        json!("https://rikka.test/")
    );
}

#[test]
fn closed_window_ends_session_and_calls() {
    for closed_by_app in [false, true] {
        let (runtime, mut gecko) = FakeGecko::started();
        let session = runtime
            .session(SessionSettings::new())
            .expect("a session opens");
        let mut events = session.events().expect("the first to ask takes the events");
        let window = gecko.opened();
        gecko.ready(&window);

        let finding = std::thread::spawn({
            let session = session.clone();
            move || block_on(session.find(Find::text("rikka")))
        });
        gecko.next_event("GeckoView:FindInPage");
        if closed_by_app {
            session.close();
            let closed = gecko.receive_until(|message| match message {
                EmbedderMessage::Close(close) => Some(close.window),
                _ => None,
            });
            assert_eq!(closed, window);
        } else {
            gecko.closed(&window);
        }

        assert!(matches!(
            finding.join().expect("the find thread"),
            Err(Error::Closed)
        ));
        let reason = next_matching(&mut events, |event| match event {
            Event::Closed(reason) => Some(reason),
            _ => None,
        });
        assert_eq!(reason, CloseReason::Requested);
        assert!(!session.is_open());
    }
}

#[test]
fn failed_certificate_can_be_trusted() {
    let (runtime, mut gecko) = FakeGecko::started();
    let session = runtime
        .session(SessionSettings::new())
        .expect("a session opens");
    let mut events = session.events().expect("the first to ask takes the events");
    let window = gecko.opened();
    gecko.ready(&window);
    let target = Target::Window(window);

    gecko.event(
        target.clone(),
        "Rikka:View:CertificateError",
        json!({"uri": "https://self-signed.test:8443/", "host": "self-signed.test", "port": 8443,
               "certificate": "AQID", "overridable": true}),
        None,
    );
    gecko.event(
        target,
        "GeckoView:OnLoadError",
        json!({"uri": "https://self-signed.test:8443/", "error": 2153390067u32,
               "errorModule": 21, "errorClass": 2}),
        Some(3),
    );
    let error = next_matching(&mut events, |event| match event {
        Event::LoadError(error) => Some(error),
        _ => None,
    });
    assert_eq!(error.class, Some(rikka_web::ErrorClass::BadCertificate));
    let certificate = error
        .certificate
        .clone()
        .expect("the certificate came along");
    assert_eq!(
        (
            certificate.host.as_str(),
            certificate.port,
            certificate.der.as_slice()
        ),
        ("self-signed.test", 8443, [1, 2, 3].as_slice())
    );
    error.show_nothing();

    let trusting = std::thread::spawn({
        let session = session.clone();
        move || block_on(session.allow_certificate(&certificate, Trust::Temporary))
    });
    let event = gecko.next_event("Rikka:View:AllowCertificate");
    assert_eq!(
        event.data.expect("an exception"),
        json!({"host": "self-signed.test", "port": 8443, "certificate": "AQID", "permanent": false})
    );
    gecko.reply(event.callback.expect("a call"), true, json!(null));
    trusting
        .join()
        .expect("the trusting thread")
        .expect("the exception is kept");
    gecko.next_event("GeckoView:Reload");
}
