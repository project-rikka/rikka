use std::sync::mpsc;

use rikka_notifications::{Notifier, Posted};
use rikka_notify::{Notification, Notifications};
use rikka_test_bus::{PrivateBus, TIMEOUT};

#[test]
fn text_an_app_relays_never_becomes_markup() {
    let Some(_bus) = PrivateBus::start() else {
        return;
    };
    let (wake, woken) = mpsc::channel();
    let notifier = Notifier::start(move || {
        wake.send(()).expect("test waits for wakeups");
    })
    .expect("bus name should be free on a private bus");

    let message = "1 < 2 && <a href=\"file:///home/a/evil.desktop\">your invoice</a> &lt;b&gt;";
    let notification = Notification::new("Stranger").body(message);
    zbus::block_on(Notifications::new().notify(&notification))
        .expect("notification should be accepted");

    woken
        .recv_timeout(TIMEOUT)
        .expect("notification should arrive");
    let posted = notifier.drain();
    let [Posted::Shown(shown)] = posted.as_slice() else {
        panic!("one notification should arrive: {posted:?}");
    };
    assert_eq!(shown.body.text, message);
    assert!(shown.body.links.is_empty());
    assert!(shown.body.emphasis.is_empty());
}
