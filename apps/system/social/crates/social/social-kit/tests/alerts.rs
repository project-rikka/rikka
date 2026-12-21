use social_kit::{Address, Alert, AlertKind, Alerts};

fn alert(account: &str, id: &str, at: i64) -> Alert {
    Alert {
        service: "discord",
        account: account.to_owned(),
        id: id.to_owned(),
        kind: AlertKind::Mention,
        title: id.to_owned(),
        body: String::new(),
        picture: None,
        at,
        unread: true,
        address: Address::new(Some(account.to_owned()), "https://discord.com/channels/@me"),
    }
}

fn read(account: &str, id: &str, at: i64) -> Alert {
    Alert {
        unread: false,
        ..alert(account, id, at)
    }
}

fn ids(alerts: &Alerts) -> Vec<&str> {
    alerts.iter().map(|alert| alert.id.as_str()).collect()
}

fn unread(alerts: &Alerts) -> Vec<&str> {
    alerts
        .iter()
        .filter(|alert| alert.unread)
        .map(|alert| alert.id.as_str())
        .collect()
}

#[test]
fn alerts_are_newest_first_bounded_and_unique() {
    let mut alerts = Alerts::new(3);
    assert!(alerts.push(alert("a", "1", 10)));
    assert!(alerts.push(alert("a", "2", 30)));
    assert!(alerts.push(alert("a", "3", 20)));
    assert!(!alerts.push(alert("a", "2", 30)));
    assert!(!alerts.push(alert("b", "2", 5)));
    assert_eq!(ids(&alerts), ["2", "3", "1"]);
    assert!(alerts.push(alert("b", "4", 50)));
    assert_eq!(ids(&alerts), ["4", "2", "3"]);
}

#[test]
fn read_state_only_moves_to_read_until_an_alert_is_renewed() {
    let mut alerts = Alerts::new(10);
    alerts.push(alert("a", "1", 10));
    alerts.push(alert("a", "2", 20));
    assert!(alerts.push(read("a", "1", 10)));
    assert!(!alerts.push(read("a", "1", 10)));
    assert!(!alerts.push(alert("a", "1", 10)));
    assert_eq!(unread(&alerts), ["2"]);
    assert!(alerts.push(alert("a", "1", 30)));
    assert_eq!(ids(&alerts), ["1", "2"]);
    assert_eq!(unread(&alerts), ["1", "2"]);
}

#[test]
fn marking_read_reports_whether_anything_changed() {
    let mut alerts = Alerts::new(10);
    alerts.push(alert("a", "1", 1));
    alerts.push(alert("b", "2", 2));
    assert!(alerts.mark_read(|alert| alert.account == "a"));
    assert!(!alerts.mark_read(|alert| alert.account == "a"));
    assert_eq!(unread(&alerts), ["2"]);
    assert_eq!(alerts.get("a", "1").map(|alert| alert.unread), Some(false));
}

#[test]
fn keys_change_when_an_alert_is_renewed() {
    assert_eq!(alert("a", "1", 1).key(), read("a", "1", 1).key());
    assert_ne!(alert("a", "1", 1).key(), alert("a", "1", 2).key());
    assert_ne!(alert("a", "1", 1).key(), alert("b", "1", 1).key());
}

#[test]
fn forgetting_an_account_drops_its_alerts() {
    let mut alerts = Alerts::new(10);
    alerts.push(alert("a", "1", 1));
    alerts.push(alert("b", "2", 2));
    alerts.forget_account("a");
    assert_eq!(ids(&alerts), ["2"]);
}
