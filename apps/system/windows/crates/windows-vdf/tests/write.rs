use windows_vdf::Object;

fn sample() -> Object {
    Object::new().with(
        "compatibilitytools",
        Object::new().with(
            "compat_tools",
            Object::new().with(
                "My Tool",
                Object::new()
                    .with("install_path", ".")
                    .with("display_name", "Quote \" and \\ slash\tand\nline")
                    .with("to_oslist", "linux")
                    .with("to_oslist", "linux"),
            ),
        ),
    )
}

#[test]
fn written_document_uses_valve_layout() {
    let text = Object::new()
        .with("manifest", Object::new().with("version", "2"))
        .to_string();

    assert_eq!(text, "\"manifest\"\n{\n\t\"version\"\t\t\"2\"\n}\n");
}

#[test]
fn written_document_parses_back_unchanged() {
    let object = sample();

    let reparsed: Object = object.to_string().parse().expect("written text parses");

    assert_eq!(reparsed, object);
}
