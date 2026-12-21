use discord_core::{Folder, SpaceId};
use discord_wire::GuildFolders;

fn folders() -> Vec<Folder> {
    vec![
        Folder {
            id: None,
            name: None,
            color: None,
            spaces: vec![SpaceId::new(4)],
        },
        Folder {
            id: Some("-77".into()),
            name: Some("Games".into()),
            color: Some(0x5865f2),
            spaces: vec![SpaceId::new(2), SpaceId::new(3)],
        },
    ]
}

#[test]
fn arranged_folders_read_back_unchanged() {
    let written = GuildFolders::default()
        .arranged(&folders())
        .expect("numeric folder ids");

    assert_eq!(written.folders(), folders());
    assert!(written.guild_positions.is_empty());
}

#[test]
fn arranged_folders_keep_listing_positions_where_they_were_listed() {
    let listed = GuildFolders {
        folders: Vec::new(),
        guild_positions: vec![1],
    };

    let written = listed.arranged(&folders()).expect("numeric folder ids");

    assert_eq!(written.guild_positions, [4, 2, 3]);
}

#[test]
fn folder_ids_that_are_not_numbers_are_refused() {
    let mut unreadable = folders();
    unreadable[1].id = Some("games".into());

    assert_eq!(GuildFolders::default().arranged(&unreadable), None);
}
