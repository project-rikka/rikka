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
        address: Address::new(Some(account.to_owned()), "https://discord.com/channels/@me"),
    }
}

fn ids(alerts: &Alerts) -> Vec<&str> {
    alerts.iter().map(|alert| alert.id.as_str()).collect()
}

#[test]
fn alerts_are_newest_first_bounded_and_unique() {
    let mut alerts = Alerts::new(3);
    assert!(alerts.push(alert("a", "1", 10)));
    assert!(alerts.push(alert("a", "2", 30)));
    assert!(alerts.push(alert("a", "3", 20)));
    assert!(!alerts.push(alert("a", "2", 40)));
    assert!(alerts.push(alert("b", "2", 5)));
    assert_eq!(ids(&alerts), ["2", "3", "1"]);
    assert!(alerts.push(alert("b", "4", 50)));
    assert_eq!(ids(&alerts), ["4", "2", "3"]);
}

#[test]
fn forgetting_an_account_drops_its_alerts() {
    let mut alerts = Alerts::new(10);
    alerts.push(alert("a", "1", 1));
    alerts.push(alert("b", "2", 2));
    alerts.forget_account("a");
    assert_eq!(ids(&alerts), ["2"]);
}
