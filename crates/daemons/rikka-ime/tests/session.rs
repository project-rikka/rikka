use rikka_ime::{DEFAULT_LAYOUT, InputSource, Keymap};

#[test]
fn input_sources_compile_as_xkb_groups() {
    let keymap = Keymap::from_sources(
        &[
            InputSource::layout("us"),
            InputSource::layout("jp").variant("kana"),
            InputSource::layout("de"),
        ],
        "pc105",
        Some(String::new()),
    );
    assert_eq!(keymap.layout, "us,jp,de");
    assert_eq!(keymap.variant, ",kana,");
    assert_eq!(keymap.describe(), "us,jp(kana),de");
    assert!(keymap.options.is_none());

    let many: Vec<InputSource> = (0..6).map(|_| InputSource::layout("us")).collect();
    assert_eq!(
        Keymap::from_sources(&many, "pc105", None).layout,
        "us,us,us,us"
    );

    assert_eq!(
        Keymap::from_sources(&[], "pc105", None).layout,
        DEFAULT_LAYOUT
    );
}
