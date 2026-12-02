use std::os::unix::fs::PermissionsExt;

use rikka_remote_link::Pin;
use viewer_hosts::{Host, Hosts};

#[test]
fn hosts_persist_privately_and_list_by_last_use() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("viewer/hosts.json");
    let mut hosts = Hosts::default();
    for (address, used) in [("a:1", 5), ("b:1", 9), ("c:1", 1)] {
        hosts.remember(Host {
            address: address.into(),
            name: address.into(),
            pin: None,
            used,
        });
    }
    let pin = Pin::of_public_key(b"key");
    hosts.remember(Host {
        address: "c:1".into(),
        name: "renamed".into(),
        pin: Some(pin),
        used: 10,
    });
    hosts.save(&path).unwrap();
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let mut loaded = Hosts::load(&path).unwrap();
    let order: Vec<&str> = loaded
        .list()
        .iter()
        .map(|host| host.name.as_str())
        .collect();
    assert_eq!(order, ["renamed", "b:1", "a:1"]);
    assert_eq!(loaded.get("c:1").and_then(|host| host.pin), Some(pin));
    assert!(loaded.forget("b:1").is_some());
    assert!(loaded.get("b:1").is_none());
    assert_eq!(
        Hosts::load(&folder.path().join("none")).unwrap(),
        Hosts::default()
    );
}
