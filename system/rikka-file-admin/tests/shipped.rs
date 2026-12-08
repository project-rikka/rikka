use rikka_file_admin_protocol::{ACTION, SERVICE};
use rikka_xml::Element;

fn parsed(source: &str) -> Element<'_> {
    rikka_xml::parse(source).expect("shipped XML is valid")
}

#[test]
fn action_asks_for_an_administrator() {
    let policy = parsed(include_str!("../os.rikka.file-admin.policy"));
    let actions: Vec<_> = policy
        .descendants()
        .filter(|node| node.name() == "action")
        .collect();
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].attribute("id"), Some(ACTION));
    let answer = |tag: &str| {
        actions[0]
            .descendants()
            .find(|node| node.name() == tag)
            .map(|node| node.text().into_owned())
    };
    assert_eq!(answer("allow_any").as_deref(), Some("auth_admin"));
    assert_eq!(answer("allow_inactive").as_deref(), Some("auth_admin"));
    assert_eq!(answer("allow_active").as_deref(), Some("auth_admin_keep"));
}

#[test]
fn only_root_owns_service_name() {
    let conf = parsed(include_str!("../os.rikka.FileAdmin1.conf"));
    let owners: Vec<(Option<&str>, &str)> = conf
        .children_named("policy")
        .flat_map(|policy| {
            policy
                .children_named("allow")
                .filter_map(|allow| Some((policy.attribute("user"), allow.attribute("own")?)))
        })
        .collect();
    assert_eq!(owners, [(Some("root"), SERVICE)]);
}

#[test]
fn activation_starts_as_root() {
    let activation = include_str!("../os.rikka.FileAdmin1.service.in");
    let value = |key: &str| {
        activation.lines().find_map(|line| {
            line.split_once('=')
                .filter(|(found, _)| *found == key)
                .map(|(_, value)| value)
        })
    };
    assert_eq!(value("Name"), Some(SERVICE));
    assert_eq!(value("User"), Some("root"));
}
