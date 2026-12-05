use windows_shortcut::{IconLocation, Shortcut, ShowCommand};

use crate::support::{environment, fixture};

#[test]
fn id_list_only_link_resolves_its_target() {
    let shortcut = Shortcut::parse(&fixture("idlist.lnk"), &environment(&[])).unwrap();
    assert_eq!(
        shortcut,
        Shortcut {
            target: Some("C:\\Program Files\\Rikka Game\\game.exe".to_owned()),
            relative_path: None,
            arguments: Some("-windowed -w 1280".to_owned()),
            working_directory: Some("C:\\Program Files\\Rikka Game".to_owned()),
            icon: Some(IconLocation {
                path: "C:\\Program Files\\Rikka Game\\game.exe".to_owned(),
                index: 2,
            }),
            description: Some("Rikka Game".to_owned()),
            show_command: ShowCommand::Maximized,
        }
    );
}

#[test]
fn network_link_takes_the_environment_target() {
    let shortcut = Shortcut::parse(&fixture("network.lnk"), &environment(&[])).unwrap();
    assert_eq!(
        shortcut.target.as_deref(),
        Some("\\\\server\\share\\dir\\tool.exe")
    );
    assert_eq!(shortcut.arguments.as_deref(), Some("--flag"));
    assert_eq!(shortcut.description.as_deref(), Some("Network tool"));
    assert_eq!(shortcut.show_command, ShowCommand::Normal);
    assert_eq!(shortcut.icon, None);
}
