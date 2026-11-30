use proton_vaults::{
    DecryptedItem, Expansion, Folder, FolderLimit, FolderLimits, FolderTree, ItemType, Location,
    MoveBlock, Shelf, Vaults,
};
use rikka_proton_pass::{FolderId, ShareId};

use crate::items::{personal, unlocked};

const SHARE: &str = "vault-1";

fn share() -> ShareId {
    ShareId::from(SHARE)
}

fn folder(id: &str, parent: Option<&str>, name: &str) -> Folder {
    Folder {
        share: share(),
        id: FolderId::from(id),
        parent: parent.map(FolderId::from),
        name: name.to_owned(),
    }
}

fn filed() -> Vec<Folder> {
    vec![
        folder("projects", Some("work"), "Projects"),
        folder("work", None, "Work"),
        folder("alpha", Some("projects"), "Alpha"),
        folder("home", None, "home"),
    ]
}

fn at(folder: Option<&str>) -> Location {
    Location {
        share: share(),
        folder: folder.map(FolderId::from),
    }
}

fn item(id: &str, title: &str, folder: Option<&str>) -> DecryptedItem {
    let mut unlocked = unlocked(id, title, "secret");
    unlocked.entry.item_type = ItemType::Login;
    unlocked.entry.folder = folder.map(FolderId::from);
    unlocked
}

fn stocked() -> Vaults {
    let mut vaults = Vaults::new();
    vaults.set_vaults(vec![personal()]);
    vaults.set_folders(&share(), filed());
    vaults.synced(
        &share(),
        vec![
            item("bank", "Bank", None),
            item("mail", "Mail", Some("work")),
            item("repo", "Repo", Some("projects")),
            item("deep", "Deep", Some("alpha")),
        ],
    );
    vaults
}

fn shown(vaults: &Vaults) -> Vec<String> {
    let mut titles: Vec<String> = vaults
        .shown()
        .iter()
        .map(|entry| entry.title.clone())
        .collect();
    titles.sort();
    titles
}

#[test]
fn listing_shows_one_level_unless_searching() {
    let cases: [(Option<Location>, &str, &[&str]); 6] = [
        (None, "", &["Bank", "Deep", "Mail", "Repo"]),
        (Some(at(None)), "", &["Bank"]),
        (Some(at(Some("work"))), "", &["Mail"]),
        (Some(at(Some("work"))), "ep", &["Deep", "Repo"]),
        (Some(at(None)), "ep", &["Deep", "Repo"]),
        (Some(at(Some("home"))), "", &[]),
    ];

    for (chosen, keyword, expected) in cases {
        let mut vaults = stocked();
        vaults.select(chosen.clone());
        vaults.set_filter(keyword);
        assert_eq!(shown(&vaults), expected, "{chosen:?} {keyword:?}");
    }
}

#[test]
fn folder_moves_follow_tree_rules() {
    let tree = FolderTree::new(filed());
    let limits = FolderLimits {
        count: 100,
        children: 2,
        depth: 3,
    };
    let cases: [(&str, Option<&str>, Option<MoveBlock>); 6] = [
        ("projects", Some("work"), Some(MoveBlock::Here)),
        ("work", Some("alpha"), Some(MoveBlock::Inside)),
        ("work", Some("work"), Some(MoveBlock::Inside)),
        ("alpha", None, Some(MoveBlock::Children)),
        ("projects", Some("home"), None),
        ("work", Some("home"), Some(MoveBlock::Depth)),
    ];

    for (moved, parent, expected) in cases {
        let parent = parent.map(FolderId::from);
        assert_eq!(
            tree.move_block(&FolderId::from(moved), parent.as_ref(), limits),
            expected,
            "{moved} into {parent:?}"
        );
    }
}

#[test]
fn folder_creation_respects_plan_limits() {
    let tree = FolderTree::new(filed());
    let cases: [(FolderLimits, Option<&str>, Option<FolderLimit>); 4] = [
        (FolderLimits::default(), Some("alpha"), None),
        (
            FolderLimits {
                count: 4,
                ..FolderLimits::default()
            },
            None,
            Some(FolderLimit::Count),
        ),
        (
            FolderLimits {
                children: 2,
                ..FolderLimits::default()
            },
            None,
            Some(FolderLimit::Children),
        ),
        (
            FolderLimits {
                depth: 3,
                ..FolderLimits::default()
            },
            Some("alpha"),
            Some(FolderLimit::Depth),
        ),
    ];

    for (limits, parent, expected) in cases {
        let parent = parent.map(FolderId::from);
        assert_eq!(
            tree.creation_block(parent.as_ref(), limits),
            expected,
            "{limits:?} under {parent:?}"
        );
    }
}

#[test]
fn shelves_list_open_branches_in_name_order() {
    let vaults = stocked();
    let mut expansion = Expansion::default();
    let names = |shelves: Vec<Shelf>| -> Vec<(Option<String>, usize)> {
        shelves
            .into_iter()
            .map(|shelf| (shelf.at.folder.map(FolderId::into_string), shelf.depth))
            .collect()
    };

    assert_eq!(names(vaults.shelves(&expansion)), vec![(None, 0)]);

    expansion.reveal(vaults.folders(&share()), &at(Some("alpha")));
    assert_eq!(
        names(vaults.shelves(&expansion)),
        vec![
            (None, 0),
            (Some("home".to_owned()), 1),
            (Some("work".to_owned()), 1),
            (Some("projects".to_owned()), 2),
            (Some("alpha".to_owned()), 3),
        ]
    );

    expansion.toggle(&at(Some("work")));
    assert_eq!(names(vaults.shelves(&expansion)).len(), 3);
}

#[test]
fn removing_a_folder_drops_its_subtree_and_items() {
    let mut vaults = stocked();
    vaults.select(Some(at(Some("projects"))));

    vaults.remove_folder(&at(Some("work")));

    assert_eq!(vaults.selected(), Some(&at(None)));
    let tree = vaults.folders(&share()).expect("folders missing");
    assert_eq!(tree.len(), 1);
    assert_eq!(vaults.all(), 1);
}
