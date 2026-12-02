use rikka_settings::{Domain, Error, Key, Schema, Value};

fn calculator() -> Schema {
    Schema::new("com.example.calculator")
        .key(Key::bool("scientific", false))
        .key(Key::int("precision", 10).range(0..=20))
}

#[test]
fn broken_declarations_are_refused() {
    let unwritable = Schema::new("../../etc/passwd").key(Key::bool("owned", true));
    assert!(matches!(
        unwritable.validate().unwrap_err(),
        Error::InvalidDomain(_)
    ));

    let duplicate = calculator().key(Key::bool("scientific", true));
    assert!(matches!(
        duplicate.validate().unwrap_err(),
        Error::DuplicateKey { .. }
    ));

    let out_of_range = calculator().key(Key::int("rounds", 99).range(0..=10));
    let Error::BadDeclaration { reason, .. } = out_of_range.validate().unwrap_err() else {
        panic!("a default outside its range is a broken declaration")
    };
    assert!(reason.contains("rounds"), "{reason}");
}

#[test]
fn schema_serde_round_trip() {
    let schema = calculator().summary("The calculator's own settings").key(
        Key::string("angle-unit", "degrees")
            .summary("What an angle means")
            .choices(["degrees", "radians"]),
    );
    let document = toml::to_string(&schema).unwrap();
    let read: Schema = toml::from_str(&document).unwrap();
    assert_eq!(read, schema);
    assert!(
        read.key_named("angle-unit")
            .unwrap()
            .accepts(Value::String("gradians".into()))
            .is_err()
    );
}

#[test]
fn domain_is_single_path_component() {
    for name in [
        "",
        "rikka.Appearance",
        "rikka/appearance",
        "../../etc/passwd",
        "..",
        ".appearance",
        "appearance.",
        "rikka..appearance",
        "rikka appearance",
        "rikka\\appearance",
    ] {
        assert!(
            name.parse::<Domain>().is_err(),
            "accepted {name:?} as a domain"
        );
    }
    assert!("k".repeat(129).parse::<Domain>().is_err());

    #[derive(serde::Deserialize)]
    struct Holder {
        value: Domain,
    }
    let read = toml::from_str::<Holder>("value = 'rikka.appearance'").expect("domain should parse");
    assert_eq!(read.value.as_str(), "rikka.appearance");
    assert!(toml::from_str::<Holder>("value = '../../etc/passwd'").is_err());
}
