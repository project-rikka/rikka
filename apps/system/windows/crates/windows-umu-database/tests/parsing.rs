use windows_umu_database::{Database, Store, UmuId};

use crate::support;

#[test]
fn fixture_parses_and_skips_broken_rows() {
    let database = support::database();
    assert_eq!(database.len(), 70);
    assert_eq!(database.skipped(), 2);
}

#[test]
fn quoted_fields_keep_commas_quotes_and_newlines() {
    let database = support::database();
    let record = |title: &str| {
        database
            .records()
            .find(|record| record.title == title)
            .expect("record exists")
    };
    assert_eq!(record("Warhammer 40,000: Space Marine").store, Store::Gog);
    let quoted = record("The \"Quoted\" Game: Director's Cut");
    assert_eq!(quoted.notes.as_deref(), Some("Says \"hello\", then leaves"));
    assert_eq!(quoted.acronym.as_deref(), Some("tqg"));
    assert_eq!(
        record("Multi Line Notes").notes.as_deref(),
        Some("first line\nsecond line")
    );
    assert_eq!(record("Tab\tName").store, Store::Steam);
}

#[test]
fn byte_order_mark_and_crlf_are_accepted() {
    let text =
        "\u{feff}TITLE,STORE,CODENAME,UMU_ID\r\n\"A, B\",gog,1,umu-1\r\n\r\nC,egs,Ginger,umu-2";
    let database = Database::parse(text).expect("parses");
    let titles: Vec<&str> = database
        .records()
        .map(|record| record.title.as_str())
        .collect();
    assert_eq!(titles, ["A, B", "C"]);
}

#[test]
fn stores_codenames_and_executables_are_typed() {
    let database = support::database();
    let by_title = |title: &str, store: Store| {
        database
            .records()
            .find(|record| record.title == title && record.store == store)
            .expect("record exists")
            .clone()
    };
    assert_eq!(
        by_title("Age of Wonders", Store::Humble)
            .codename
            .as_deref(),
        Some("ageofwonders")
    );
    assert_eq!(by_title("Zero Zone", Store::None).codename, None);
    assert_eq!(
        by_title("Zero Zone", Store::None).executable_name(),
        Some("ZeroZone.exe")
    );
    assert_eq!(
        by_title("Tab\tName", Store::Steam).executable_name(),
        Some("tab.exe")
    );
    assert_eq!(
        by_title("Unknown Store Game", Store::Other("newstore".to_owned())).notes,
        None
    );
    assert_eq!(
        by_title("Fallout: New Vegas", Store::Egs)
            .acronym
            .as_deref(),
        Some("FNV")
    );
}

#[test]
fn columns_are_found_by_header() {
    let text = "NOTE (Optional),UMU_ID,CODENAME,STORE,TITLE\nsome note,umu-7,none,gog,Seven\n";
    let database = Database::parse(text).expect("parses");
    let record = database.records().next().expect("one record");
    assert_eq!(record.title, "Seven");
    assert_eq!(record.notes.as_deref(), Some("some note"));
    assert_eq!(record.umu_id.as_str(), "umu-7");
}

#[test]
fn malformed_databases_are_refused() {
    let cases: [(&[u8], &str); 5] = [
        (
            b"TITLE,STORE,UMU_ID\nA,gog,umu-1\n",
            "database has no codename column",
        ),
        (
            b"TITLE,STORE,CODENAME,UMU_ID\n\"A,gog,1,umu-1\n",
            "unterminated quoted field starting on line 2",
        ),
        (
            b"TITLE,STORE,CODENAME,UMU_ID\n",
            "database has no usable records",
        ),
        (b"\xff\xfe", "database is not valid UTF-8"),
        (b"<html>not found</html>", "database has no title column"),
    ];
    for (text, message) in cases {
        let error = Database::parse(text).expect_err("refused");
        assert_eq!(error.to_string(), message);
    }
}

#[test]
fn umu_ids_are_validated_and_expose_steam_app_ids() {
    let steam: UmuId = "umu-1091500".parse().expect("valid");
    assert_eq!(steam.steam_app_id(), Some(1_091_500));
    assert_eq!(steam.to_string(), "umu-1091500");
    let standalone: UmuId = "UMU-genshin".parse().expect("valid");
    assert_eq!(standalone.as_str(), "umu-genshin");
    assert_eq!(standalone.steam_app_id(), None);
    for invalid in ["", "umu-", "1091500", "umu-a b", "steam-1"] {
        assert!(invalid.parse::<UmuId>().is_err(), "{invalid}");
    }
}
