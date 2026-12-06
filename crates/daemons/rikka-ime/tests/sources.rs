use rikka_ime::{DEFAULT_LAYOUT, Engine, Group, InputSource, Member};

fn group(members: Vec<Member>) -> Group {
    Group {
        name: "Default".to_owned(),
        default_layout: "us".to_owned(),
        members,
    }
}

fn engines(ids: &[&str]) -> Vec<Engine> {
    ids.iter()
        .map(|id| Engine {
            id: (*id).to_owned(),
            ..Engine::default()
        })
        .collect()
}

#[test]
fn sources_round_trip_through_group() {
    let sources = vec![
        InputSource::layout("jp"),
        InputSource::layout("us").variant("intl"),
        InputSource::layout("jp").engine("mozc"),
        InputSource::layout("de").variant("neo").engine("rime"),
    ];

    let held = group(Vec::new()).with_sources(&sources, &engines(&["mozc", "rime"]));

    assert_eq!(held.sources(), sources);
    assert_eq!(held.default_layout, "jp");
}

#[test]
fn members_without_layout_take_the_engine_or_default_layout() {
    let input = Group {
        name: "Default".to_owned(),
        default_layout: String::new(),
        members: vec![Member::new("keyboard-fr-bepo"), Member::new("mozc")],
    };

    assert_eq!(
        input.sources(),
        [
            InputSource::layout("fr").variant("bepo"),
            InputSource::layout(DEFAULT_LAYOUT).engine("mozc"),
        ]
    );
}

#[test]
fn group_holds_only_sources_whose_engine_is_installed() {
    let wanted = [
        InputSource::layout("jp"),
        InputSource::layout("jp").engine("mozc"),
    ];

    let held = group(Vec::new()).with_sources(&wanted, &engines(&[]));

    assert_eq!(held.sources(), [InputSource::layout("jp")]);
}

#[test]
fn edits_in_fcitx_keep_sources_it_cannot_hold_yet() {
    let wanted = [
        InputSource::layout("jp"),
        InputSource::layout("jp").engine("mozc"),
        InputSource::layout("us"),
        InputSource::layout("kr").engine("hangul"),
    ];
    let installed = engines(&["hangul"]);
    let reordered = group(vec![
        Member::new("hangul").with_layout("kr"),
        Member::new("keyboard-jp").with_layout("jp"),
    ]);

    assert_eq!(
        reordered.sources_keeping(&wanted, &installed),
        [
            InputSource::layout("kr").engine("hangul"),
            InputSource::layout("jp"),
            InputSource::layout("jp").engine("mozc"),
        ],
        "us was removed in fcitx, mozc stays after the source it followed"
    );

    let emptied = group(vec![Member::new("hangul").with_layout("kr")]);
    assert_eq!(
        emptied.sources_keeping(&wanted, &installed),
        [
            InputSource::layout("jp").engine("mozc"),
            InputSource::layout("kr").engine("hangul"),
        ],
        "a source whose anchor is gone moves to the front"
    );
}
