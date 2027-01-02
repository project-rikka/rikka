use rikka_nt_domains::{Invalid, Rules, decode, prepare};

type Conversion = fn(&[u16], Rules) -> Result<Vec<u16>, Invalid>;

fn converted(convert: Conversion, name: &str, rules: Rules) -> Option<String> {
    let name: Vec<u16> = name.encode_utf16().collect();
    let converted = convert(&name, rules).ok()?;
    Some(String::from_utf16(&converted).expect("names are text"))
}

#[test]
fn names_are_prepared() {
    let cases = [
        ("Example.COM", Some("Example.COM")),
        ("BÜCHER.example", Some("bücher.example")),
        ("straße.de", Some("strasse.de")),
        ("日本語。ＪＰ", Some("日本語.jp")),
        ("xn--bcher-kva.example", Some("xn--bcher-kva.example")),
        ("a..b", None),
        ("", None),
    ];
    for (name, expected) in cases {
        let found = converted(prepare, name, Rules::default());
        assert_eq!(found.as_deref(), expected, "{name}");
    }
}

#[test]
fn names_are_decoded() {
    let cases = [
        ("localhost", Some("localhost")),
        ("www.XN--bcher-kva.example", Some("www.bücher.example")),
        ("xn--wgv71a119e.jp", Some("日本語.jp")),
        ("xn--a-ecp.ru", None),
    ];
    for (name, expected) in cases {
        let found = converted(decode, name, Rules::default());
        assert_eq!(found.as_deref(), expected, "{name}");
    }
}

#[test]
fn strict_names_have_only_letters_digits_and_hyphens() {
    let strict = Rules { is_strict: true };
    assert_eq!(converted(prepare, "my_host", strict), None);
    assert_eq!(
        converted(prepare, "my-host", strict).as_deref(),
        Some("my-host")
    );
    let lenient = converted(prepare, "my_host", Rules::default());
    assert_eq!(lenient.as_deref(), Some("my_host"));
}

#[test]
fn long_labels_and_broken_text_are_refused() {
    assert_eq!(converted(prepare, &"a".repeat(64), Rules::default()), None);
    assert_eq!(prepare(&[0xd800], Rules::default()), Err(Invalid));
}
