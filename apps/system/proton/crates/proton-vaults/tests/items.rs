use jiff::Timestamp;
use proton_vaults::{
    Card, DecryptedItem, Draft, Entry, ItemType, OpenedItem, Site, Ssh, Strength, Vault, Vaults,
    Wifi,
};
use rikka_proton_pass::{
    Item, ItemContent, ItemFlags, ItemId, ItemLogin, Metadata, Passkey, ShareId,
};

pub(crate) fn entry(share: &str, id: &str, title: &str, item_type: ItemType) -> Entry {
    Entry {
        share: ShareId::from(share),
        id: ItemId::from(id),
        folder: None,
        item_type,
        title: title.to_owned(),
        subtitle: "person@proton.me".to_owned(),
        site: Some(Site::new("https://proton.me")),
        pinned: false,
        trashed: false,
        has_code: false,
        strength: Some(Strength::Strong),
        flags: ItemFlags::default(),
        revision: 1,
        created: Timestamp::from_second(5).unwrap(),
        modified: Timestamp::from_second(10).unwrap(),
        used: Timestamp::from_second(0).unwrap(),
    }
}

pub(crate) fn personal() -> Vault {
    Vault {
        share: ShareId::from("vault-1"),
        name: "Personal".to_owned(),
        description: String::new(),
        icon: 2,
        color: 2,
        writable: true,
    }
}

pub(crate) fn unlocked(id: &str, title: &str, password: &str) -> DecryptedItem {
    DecryptedItem {
        entry: entry("vault-1", id, title, ItemType::Login),
        opened: OpenedItem {
            id: ItemId::from(id),
            title: title.to_owned(),
            password: password.to_owned(),
            ..opened(login(0))
        },
    }
}

fn opened(raw: Item) -> OpenedItem {
    OpenedItem {
        share: ShareId::from("vault-1"),
        id: ItemId::from("item-1"),
        revision: 3,
        item_type: ItemType::Login,
        title: "Proton".to_owned(),
        note: "the note".to_owned(),
        pinned: false,
        trashed: false,
        created: Timestamp::from_second(5).unwrap(),
        modified: Timestamp::from_second(10).unwrap(),
        used: Timestamp::from_second(0).unwrap(),
        email: "person@proton.me".to_owned(),
        username: "person".to_owned(),
        password: "secret".to_owned(),
        strength: Some(Strength::Strong),
        urls: vec!["https://proton.me".to_owned()],
        totp: String::new(),
        passkeys: 1,
        alias: String::new(),
        card: Card::default(),
        wifi: Wifi::default(),
        ssh: Ssh::default(),
        fields: Vec::new(),
        sections: Vec::new(),
        raw,
    }
}

fn login(passkeys: usize) -> Item {
    Item::new(
        Metadata {
            name: "Proton".to_owned(),
            note: "the note".to_owned(),
            item_uuid: "uuid-1".to_owned(),
            custom_icon: None,
        },
        ItemContent::Login(ItemLogin {
            item_email: "person@proton.me".to_owned(),
            item_username: "person".to_owned(),
            password: "secret".to_owned(),
            urls: vec!["https://proton.me".to_owned()],
            totp_uri: String::new(),
            passkeys: vec![Passkey::default(); passkeys],
            autofill_urls: Vec::new(),
        }),
    )
}

#[test]
fn rewrite_preserves_unknown_fields() {
    let mut draft = Draft::from_opened(&opened(login(2)));
    draft.password = "another".to_owned();

    let item = draft.item();
    let login = item.login().expect("item is not a login");

    assert_eq!(login.password, "another");
    assert_eq!(login.passkeys.len(), 2);
    assert_eq!(item.uuid(), Some("uuid-1"));
}

#[test]
fn debug_output_hides_secrets() {
    let share = ShareId::from("vault-1");
    let unlocked = unlocked("item-1", "Proton", "hunter2");
    let mut vaults = Vaults::new();
    vaults.set_vaults(vec![personal()]);
    vaults.synced(&share, vec![unlocked.clone()]);

    let printed = [
        format!("{vaults:?}"),
        format!("{unlocked:?}"),
        format!("{:?}", unlocked.opened),
        format!("{:?}", Draft::from_opened(&unlocked.opened)),
    ];

    for output in printed {
        assert!(!output.contains("hunter2"), "{output}");
        assert!(!output.contains("person@proton.me"), "{output}");
    }
}
