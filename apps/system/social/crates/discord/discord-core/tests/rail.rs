use discord_core::{
    Folder, Permissions, RailEntry, RailMove, RailSpot, Space, SpaceId, SpaceNotify, SpaceSpot,
    Store, Update,
};

fn space(id: u64) -> Space {
    Space {
        id: SpaceId::new(id),
        name: format!("space {id}"),
        icon: None,
        banner: None,
        owner: None,
        muted: false,
        unavailable: false,
        permissions: Permissions::NONE,
        notify: SpaceNotify::default(),
        features: Vec::new(),
        premium_tier: 0,
    }
}

fn folder(id: Option<&str>, name: Option<&str>, spaces: &[u64]) -> Folder {
    Folder {
        id: id.map(str::to_owned),
        name: name.map(str::to_owned),
        color: None,
        spaces: spaces.iter().map(|id| SpaceId::new(*id)).collect(),
    }
}

fn store() -> Store {
    let mut store = Store::default();
    for id in 1..=6 {
        store.apply(Update::Space(space(id)));
    }
    store.apply(Update::Folders(vec![
        folder(None, None, &[1]),
        folder(Some("9"), Some("Games"), &[2, 3]),
        folder(None, None, &[4]),
        folder(Some("12"), None, &[5]),
    ]));
    store
}

fn shown(folders: &[Folder]) -> String {
    let spaces = |folder: &Folder| {
        folder
            .spaces
            .iter()
            .map(|space| space.get().to_string())
            .collect::<Vec<_>>()
            .join(" ")
    };
    folders
        .iter()
        .map(|folder| match &folder.id {
            Some(id) => format!("{id}[{}]", spaces(folder)),
            None => spaces(folder),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn id(raw: u64) -> SpaceId {
    SpaceId::new(raw)
}

fn to_rail(spot: RailSpot) -> SpaceSpot {
    SpaceSpot::Rail(spot)
}

#[test]
fn moves_rearrange_the_whole_rail() {
    let cases = [
        (
            RailMove::Space {
                space: id(4),
                to: to_rail(RailSpot::Before(RailEntry::Space(id(1)))),
            },
            "6 4 1 9[2 3] 12[5]",
        ),
        (
            RailMove::Space {
                space: id(1),
                to: to_rail(RailSpot::End),
            },
            "6 9[2 3] 4 12[5] 1",
        ),
        (
            RailMove::Space {
                space: id(2),
                to: to_rail(RailSpot::Before(RailEntry::Folder("9".into()))),
            },
            "6 1 2 9[3] 4 12[5]",
        ),
        (
            RailMove::Space {
                space: id(5),
                to: to_rail(RailSpot::Before(RailEntry::Folder("12".into()))),
            },
            "6 1 9[2 3] 4 5",
        ),
        (
            RailMove::Space {
                space: id(4),
                to: SpaceSpot::Folder {
                    folder: "9".into(),
                    before: id(3),
                },
            },
            "6 1 9[2 4 3] 12[5]",
        ),
        (
            RailMove::Space {
                space: id(3),
                to: SpaceSpot::Folder {
                    folder: "9".into(),
                    before: id(2),
                },
            },
            "6 1 9[3 2] 4 12[5]",
        ),
        (
            RailMove::Folder {
                folder: "9".into(),
                to: RailSpot::End,
            },
            "6 1 4 12[5] 9[2 3]",
        ),
        (
            RailMove::Folder {
                folder: "12".into(),
                to: RailSpot::Before(RailEntry::Space(id(6))),
            },
            "12[5] 6 1 9[2 3] 4",
        ),
        (
            RailMove::Stack {
                space: id(4),
                onto: id(1),
            },
            "6 13[1 4] 9[2 3] 12[5]",
        ),
        (
            RailMove::Stack {
                space: id(5),
                onto: id(6),
            },
            "13[6 5] 1 9[2 3] 4",
        ),
        (
            RailMove::File {
                space: id(1),
                folder: "12".into(),
            },
            "6 9[2 3] 4 12[5 1]",
        ),
        (
            RailMove::File {
                space: id(2),
                folder: "9".into(),
            },
            "6 1 9[3 2] 4 12[5]",
        ),
    ];
    let store = store();
    for (change, expected) in cases {
        let arranged = store
            .arranged(&change)
            .unwrap_or_else(|| panic!("{change:?} applies"));
        assert_eq!(shown(&arranged), expected, "{change:?}");
    }
}

#[test]
fn stale_and_idle_moves_change_nothing() {
    let store = store();
    let stale = [
        RailMove::Space {
            space: id(7),
            to: to_rail(RailSpot::End),
        },
        RailMove::Stack {
            space: id(1),
            onto: id(2),
        },
        RailMove::Stack {
            space: id(1),
            onto: id(1),
        },
        RailMove::Folder {
            folder: "99".into(),
            to: RailSpot::End,
        },
        RailMove::File {
            space: id(5),
            folder: "12".into(),
        },
        RailMove::Space {
            space: id(1),
            to: to_rail(RailSpot::Before(RailEntry::Folder("9".into()))),
        },
        RailMove::Space {
            space: id(4),
            to: SpaceSpot::Folder {
                folder: "9".into(),
                before: id(6),
            },
        },
    ];
    for change in stale {
        assert_eq!(store.arranged(&change), None, "{change:?}");
    }
}

#[test]
fn moved_folders_keep_their_name() {
    let arranged = store()
        .arranged(&RailMove::Space {
            space: id(4),
            to: SpaceSpot::Folder {
                folder: "9".into(),
                before: id(2),
            },
        })
        .expect("filed");
    let games = arranged
        .iter()
        .find(|folder| folder.id.as_deref() == Some("9"))
        .expect("folder kept");
    assert_eq!(games.name.as_deref(), Some("Games"));
}
