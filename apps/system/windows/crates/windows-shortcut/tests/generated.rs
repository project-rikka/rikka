use windows_shortcut::{IconLocation, Shortcut, ShowCommand};

use crate::support::*;

fn parse(data: &[u8], pairs: &[(&str, &str)]) -> Shortcut {
    Shortcut::parse(data, &environment(pairs)).expect("shortcut parses")
}

fn unicode_strings(entries: &[(&str, bool)]) -> Vec<Vec<u8>> {
    entries
        .iter()
        .filter(|(_, present)| *present)
        .map(|(text, _)| string_entry(text, true))
        .collect()
}

#[test]
fn link_info_prefers_unicode_paths() {
    let info = local_link_info(&LinkInfoStrings {
        base_ansi: Some(b"C:\\Games\\Ansi"),
        base_wide: Some("C:\\Games\\Wide Ä"),
        suffix_ansi: b"ansi.exe",
        suffix_wide: Some("wide.exe"),
    });
    let data = assemble(header(HAS_LINK_INFO | IS_UNICODE, 0, 1), &[info], &[]);
    assert_eq!(
        parse(&data, &[]).target.as_deref(),
        Some("C:\\Games\\Wide Ä\\wide.exe")
    );
}

#[test]
fn link_info_target_cases() {
    let cases: [(&str, LinkInfoStrings<'_>, &str); 4] = [
        (
            "ansi only",
            LinkInfoStrings {
                base_ansi: Some(b"C:\\Games\\Ansi"),
                base_wide: None,
                suffix_ansi: b"a.exe",
                suffix_wide: None,
            },
            "C:\\Games\\Ansi\\a.exe",
        ),
        (
            "empty suffix",
            LinkInfoStrings {
                base_ansi: Some(b"C:\\Games\\a.exe"),
                base_wide: None,
                suffix_ansi: b"",
                suffix_wide: None,
            },
            "C:\\Games\\a.exe",
        ),
        (
            "base ends with separator",
            LinkInfoStrings {
                base_ansi: Some(b"D:\\"),
                base_wide: None,
                suffix_ansi: b"setup.exe",
                suffix_wide: None,
            },
            "D:\\setup.exe",
        ),
        (
            "wide only suffix",
            LinkInfoStrings {
                base_ansi: Some(b"C:\\x"),
                base_wide: Some("C:\\x"),
                suffix_ansi: b"",
                suffix_wide: Some("y.exe"),
            },
            "C:\\x\\y.exe",
        ),
    ];
    for (name, strings, expected) in cases {
        let data = assemble(
            header(HAS_LINK_INFO, 0, 1),
            &[local_link_info(&strings)],
            &[],
        );
        assert_eq!(
            parse(&data, &[]).target.as_deref(),
            Some(expected),
            "{name}"
        );
    }
}

#[test]
fn network_link_info_joins_share_and_suffix() {
    for unicode_share in [false, true] {
        let info = network_link_info("\\\\nas\\games", "retro\\run.exe", unicode_share);
        let data = assemble(header(HAS_LINK_INFO, 0, 1), &[info], &[]);
        assert_eq!(
            parse(&data, &[]).target.as_deref(),
            Some("\\\\nas\\games\\retro\\run.exe"),
            "unicode {unicode_share}"
        );
    }
}

#[test]
fn environment_target_expands_with_any_case() {
    let block = environment_block(
        0xa000_0001,
        "%ProgramFiles%\\Game\\g.exe",
        "%ProgramFiles%\\Game\\g.exe",
    );
    let data = assemble(
        header(HAS_ARGUMENTS | IS_UNICODE, 0, 1),
        &[string_entry("-x", true)],
        &[block],
    );
    for key in ["ProgramFiles", "PROGRAMFILES", "programfiles"] {
        let shortcut = parse(&data, &[(key, "C:\\Program Files")]);
        assert_eq!(
            shortcut.target.as_deref(),
            Some("C:\\Program Files\\Game\\g.exe"),
            "{key}"
        );
    }
}

#[test]
fn unresolved_environment_target_falls_back_to_link_info() {
    let block = environment_block(
        0xa000_0001,
        "%ProgramFiles%\\Game\\g.exe",
        "%ProgramFiles%\\Game\\g.exe",
    );
    let info = local_link_info(&LinkInfoStrings {
        base_ansi: Some(b"C:\\Program Files\\Game"),
        base_wide: None,
        suffix_ansi: b"g.exe",
        suffix_wide: None,
    });
    let data = assemble(header(HAS_LINK_INFO, 0, 1), &[info], &[block]);
    assert_eq!(
        parse(&data, &[]).target.as_deref(),
        Some("C:\\Program Files\\Game\\g.exe")
    );
    assert_eq!(
        parse(&data, &[("ProgramFiles", "Z:\\pf")])
            .target
            .as_deref(),
        Some("Z:\\pf\\Game\\g.exe")
    );
}

#[test]
fn unresolved_variables_stay_visible_without_alternatives() {
    let block = environment_block(0xa000_0001, "%Missing%\\x\\100%\\g.exe", "");
    let data = assemble(header(0, 0, 1), &[], &[block]);
    assert_eq!(
        parse(&data, &[]).target.as_deref(),
        Some("%Missing%\\x\\100%\\g.exe")
    );
    assert_eq!(
        parse(&data, &[("Missing", "M")]).target.as_deref(),
        Some("M\\x\\100%\\g.exe")
    );
}

#[test]
fn icon_prefers_environment_block_and_expands() {
    let block = environment_block(0xa000_0007, "", "%SystemRoot%\\system32\\shell32.dll");
    let strings = [string_entry("C:\\Windows\\system32\\shell32.dll", true)];
    let data = assemble(
        header(HAS_ICON_LOCATION | IS_UNICODE, -3, 1),
        &strings,
        &[block],
    );
    let expected = Some(IconLocation {
        path: "D:\\Win\\system32\\shell32.dll".to_owned(),
        index: -3,
    });
    assert_eq!(parse(&data, &[("SystemRoot", "D:\\Win")]).icon, expected);
    let kept = Some(IconLocation {
        path: "C:\\Windows\\system32\\shell32.dll".to_owned(),
        index: -3,
    });
    assert_eq!(parse(&data, &[]).icon, kept);
}

#[test]
fn string_data_fields_are_read_in_order() {
    let names = [
        ("Game", true),
        ("..\\game.exe", true),
        ("C:\\Games\\%Sub%", true),
        ("-a \"b c\"", true),
        ("%SystemRoot%\\i.ico", true),
    ];
    let flags = HAS_NAME
        | HAS_RELATIVE_PATH
        | HAS_WORKING_DIR
        | HAS_ARGUMENTS
        | HAS_ICON_LOCATION
        | IS_UNICODE;
    let data = assemble(header(flags, 4, 7), &unicode_strings(&names), &[]);
    let shortcut = parse(&data, &[("Sub", "Deep")]);
    assert_eq!(shortcut.description.as_deref(), Some("Game"));
    assert_eq!(shortcut.relative_path.as_deref(), Some("..\\game.exe"));
    assert_eq!(
        shortcut.working_directory.as_deref(),
        Some("C:\\Games\\Deep")
    );
    assert_eq!(shortcut.arguments.as_deref(), Some("-a \"b c\""));
    assert_eq!(
        shortcut.icon.map(|icon| (icon.path, icon.index)),
        Some(("%SystemRoot%\\i.ico".to_owned(), 4))
    );
    assert_eq!(shortcut.show_command, ShowCommand::Minimized);
    assert_eq!(shortcut.target, None);
}

#[test]
fn show_command_values_map() {
    let cases = [
        (1, ShowCommand::Normal),
        (3, ShowCommand::Maximized),
        (7, ShowCommand::Minimized),
        (2, ShowCommand::Normal),
        (0, ShowCommand::Normal),
    ];
    for (value, expected) in cases {
        assert_eq!(
            parse(&assemble(header(0, 0, value), &[], &[]), &[]).show_command,
            expected,
            "{value}"
        );
    }
}

#[test]
fn ansi_strings_use_a_guessed_code_page() {
    let cases: [(&str, &[u8], &str); 2] = [
        (
            "shift jis",
            b"\x83\x51\x81\x5b\x83\x80\x81\x5c\x83\x5c\x83\x74\x83\x67",
            "ゲーム―ソフト",
        ),
        ("latin", b"Caf\xe9 Cr\xe8me", "Café Crème"),
    ];
    for (name, bytes, expected) in cases {
        let flags = HAS_NAME;
        let data = assemble(header(flags, 0, 1), &[raw_string_entry(bytes)], &[]);
        assert_eq!(
            parse(&data, &[]).description.as_deref(),
            Some(expected),
            "{name}"
        );
    }
}

#[test]
fn ansi_string_data_stops_at_nul() {
    let data = assemble(
        header(HAS_NAME, 0, 1),
        &[raw_string_entry(b"abc\0def")],
        &[],
    );
    assert_eq!(parse(&data, &[]).description.as_deref(), Some("abc"));
}

type IdListCase<'a> = (&'a str, Vec<Vec<u8>>, Option<&'a str>);

fn path_items(names: &[&str]) -> Vec<Vec<u8>> {
    let mut items = vec![root_item(MY_COMPUTER), drive_item("D:\\")];
    items.extend(names.iter().map(|name| folder_item(name)));
    items
}

#[test]
fn id_list_paths_resolve() {
    let mut with_file = path_items(&["Games"]);
    with_file.push(file_item("run.exe"));
    let mut long_names = path_items(&[]);
    long_names.push(unicode_folder_item("Ünïcode Folder"));
    long_names.push(file_item_with_long_name(
        "PROGRA~1.EXE",
        "Program With Long Name.exe",
    ));
    let cases: Vec<IdListCase<'_>> = vec![
        ("drive only", path_items(&[]), Some("D:\\")),
        ("folders", path_items(&["a", "b"]), Some("D:\\a\\b")),
        ("file", with_file, Some("D:\\Games\\run.exe")),
        (
            "long names",
            long_names,
            Some("D:\\Ünïcode Folder\\Program With Long Name.exe"),
        ),
        (
            "no drive",
            vec![root_item(MY_COMPUTER), folder_item("a")],
            None,
        ),
        (
            "unknown item",
            vec![
                root_item(MY_COMPUTER),
                drive_item("D:\\"),
                item(&[0x71, 0, 0]),
            ],
            None,
        ),
        ("empty", Vec::new(), None),
    ];
    for (name, items, expected) in cases {
        let data = assemble(header(HAS_ID_LIST, 0, 1), &[id_list(&items)], &[]);
        assert_eq!(parse(&data, &[]).target.as_deref(), expected, "{name}");
    }
}

#[test]
fn known_folder_roots_the_remaining_items() {
    let first = root_item(PROGRAM_FILES);
    let items = [first.clone(), folder_item("Rikka"), file_item("app.exe")];
    let block = known_folder_block(PROGRAM_FILES, first.len() as u32);
    let data = assemble(header(HAS_ID_LIST, 0, 1), &[id_list(&items)], &[block]);
    assert_eq!(
        parse(&data, &[("ProgramFiles", "C:\\Program Files")])
            .target
            .as_deref(),
        Some("C:\\Program Files\\Rikka\\app.exe")
    );
    assert_eq!(
        parse(&data, &[]).target.as_deref(),
        Some("%ProgramFiles%\\Rikka\\app.exe")
    );
}

#[test]
fn unknown_known_folder_is_ignored() {
    let items = path_items(&["x"]);
    let block = known_folder_block("11111111-2222-3333-4444-555555555555", 0);
    let data = assemble(header(HAS_ID_LIST, 0, 1), &[id_list(&items)], &[block]);
    assert_eq!(parse(&data, &[]).target.as_deref(), Some("D:\\x"));
}

#[test]
fn ansi_item_names_are_decoded() {
    let items = [
        root_item(MY_COMPUTER),
        drive_item("C:\\"),
        raw_name_item(0x31, b"Caf\xe9 Games"),
        file_item("g.exe"),
    ];
    let data = assemble(header(HAS_ID_LIST, 0, 1), &[id_list(&items)], &[]);
    assert_eq!(
        parse(&data, &[]).target.as_deref(),
        Some("C:\\Café Games\\g.exe")
    );
}

#[test]
fn unknown_extra_blocks_are_skipped() {
    let unknown = [
        &16u32.to_le_bytes()[..],
        &0xa000_0009u32.to_le_bytes(),
        &[7; 8],
    ]
    .concat();
    let data = assemble(
        header(HAS_NAME | IS_UNICODE, 0, 1),
        &[string_entry("n", true)],
        &[unknown],
    );
    assert_eq!(parse(&data, &[]).description.as_deref(), Some("n"));
}

#[test]
fn missing_terminal_block_is_accepted() {
    let mut data = header(HAS_NAME | IS_UNICODE, 0, 1);
    data.extend_from_slice(&string_entry("n", true));
    assert_eq!(parse(&data, &[]).description.as_deref(), Some("n"));
}
