use rikka_theme::{
    EditorColor, Error, Folder, Hue, Origin, Role, TerminalColor, ThemeColors, ThemeRegistry,
    ThemeSpec, Token, UserThemes, Variant, builtin_themes,
};
use rikka_types::{Color, Lens};

use crate::support::theme_toml;

#[test]
fn parses_complete_theme_ignoring_unknown_keys() {
    let spec = ThemeSpec::from_toml_str(&format!(
        "future_key = 1\nopacity = 0.42\n{}\n[lens]\nbevel = 20.0\ndepth = 50.0\nindex = 2.0\n",
        theme_toml("sample", "#123456")
    ))
    .expect("complete theme parses");

    assert_eq!(spec.name, "Sample");
    assert_eq!(spec.slug, "sample");
    assert_eq!(spec.variant, Variant::Dark);
    assert_eq!(spec.author, None);
    assert_eq!(spec.opacity, 0.42);
    assert_eq!(spec.colors.accent(), Color::rgb8(0x12, 0x34, 0x56));
    let lens = spec.lens.expect("named lens");
    assert_eq!(lens.bevel(), 20.0);
    assert_eq!(lens.depth(), 50.0);
    assert_eq!(lens.ior(), 2.0);
    assert_eq!(lens.dispersion(), Lens::new().dispersion());

    let plain = ThemeSpec::from_toml_str(&theme_toml("sample", "#123456")).expect("valid theme");
    assert_eq!(plain.opacity, 1.0);
    assert_eq!(plain.lens, None);
}

#[test]
fn rejects_missing_or_invalid_values() {
    let sample = theme_toml("sample", "#123456");
    for toml in [
        "name = \"X\"\nslug = \"x\"\nvariant = \"dark\"\n[colors]\n".to_owned(),
        sample.replace("#123456", "not-a-color"),
    ] {
        assert!(matches!(
            ThemeSpec::from_toml_str(&toml),
            Err(Error::Parse(_))
        ));
    }
    for slug in ["", "Has Space", "UPPER", "../escape"] {
        assert!(
            matches!(
                ThemeSpec::from_toml_str(&theme_toml(slug, "#123456")),
                Err(Error::InvalidSlug(_))
            ),
            "{slug:?}"
        );
    }
    assert!(matches!(
        ThemeSpec::from_toml_str(&format!("opacity = 1.5\n{sample}")),
        Err(Error::InvalidOpacity(_))
    ));
    assert!(matches!(
        ThemeSpec::from_toml_str(&format!("mica = \"base\"\n{sample}\n[lens]\nbevel = 40\n")),
        Err(Error::LensWithMica)
    ));
}

#[test]
fn theme_dir_overrides_builtins_and_reports_errors() {
    let dir = tempfile::tempdir().expect("create theme dir");
    let builtin_slug = builtin_themes()[0].slug.clone();
    let write = |name: &str, contents: &str| {
        std::fs::write(dir.path().join(name), contents).expect("write theme file");
    };
    write("override.toml", &theme_toml(&builtin_slug, "#ff00aa"));
    write("extra.toml", &theme_toml("extra", "#00aaff"));
    write("broken.toml", "name = ");
    write("notes.txt", "not a theme");

    let mut registry = ThemeRegistry::embedded();
    let report = registry
        .load_dir(dir.path(), Folder::User)
        .expect("theme dir loads");

    assert_eq!(
        report.loaded,
        vec!["extra".to_owned(), builtin_slug.clone()]
    );
    assert_eq!(report.errors.len(), 1);
    assert_eq!(report.errors[0].path, dir.path().join("broken.toml"));
    assert_eq!(
        registry.get(&builtin_slug).expect("theme overridden").name,
        "Sample"
    );
    assert!(registry.get("extra").is_some());
    assert_eq!(
        registry.origin("extra"),
        Some(&Origin::User(dir.path().join("extra.toml")))
    );
    assert_eq!(registry.len(), builtin_themes().len() + 1);

    let mut empty = ThemeRegistry::new();
    let report = empty
        .load_dir(dir.path().join("missing"), Folder::System)
        .expect("missing dir loads empty");
    assert!(report.loaded.is_empty() && report.errors.is_empty());
    assert!(empty.is_empty());
}

#[test]
fn minimal_theme_needs_only_base_and_accent() {
    let spec = ThemeSpec::from_toml_str(
        "name = \"Mini\"\nslug = \"mini\"\nvariant = \"dark\"\n[colors]\nbase = \"#1b1d24\"\naccent = \"#7aa2f7\"\n",
    )
    .expect("minimal theme parses");
    assert_eq!(spec.colors.declared().count(), 2);
    for missing in ["base", "accent"] {
        let source = format!(
            "name = \"X\"\nslug = \"x\"\nvariant = \"dark\"\n[colors]\n{missing}x = \"#000000\"\n"
        );
        assert!(matches!(
            ThemeSpec::from_toml_str(&source),
            Err(Error::Parse(_))
        ));
    }
}

#[test]
fn written_themes_read_back_unchanged() {
    let mut custom = ThemeSpec::new(
        "Quote \" and ünïcode",
        "custom",
        Variant::Light,
        ThemeColors::new(Color::hex(0xfafafa), Color::hex(0x3584e4))
            .with(Role::Muted, Color::hex(0x5e5c64)),
    )
    .expect("valid slug");
    custom.author = Some("Someone".to_owned());
    custom.opacity = 0.42;
    custom.lens = Some(Lens::new().with_bevel(20.0).with_ior(1.5));
    custom
        .terminal
        .set(TerminalColor::BrightRed, Color::hex(0xff5555));
    custom
        .syntax
        .set(Token::Keyword, Color::rgba8(0xff, 0x79, 0xc6, 0x80));
    custom
        .terminal
        .set(TerminalColor::SelectionBackground, Color::hex(0x44475a));
    custom
        .editor
        .set(EditorColor::Inserted, Color::rgba8(0x50, 0xfa, 0x7b, 0x20));

    for spec in builtin_themes().iter().chain([&custom]) {
        let written = spec.to_toml();
        let read = ThemeSpec::from_toml_str(&written)
            .unwrap_or_else(|error| panic!("`{}` reads back: {error}\n{written}", spec.slug));
        assert_eq!(&read, spec, "{written}");
    }
}

#[test]
fn declared_colours_win_over_derived_ones() {
    let mut spec = builtin_themes()[0].clone();
    let red = Color::hex(0xff0000);
    let tint = Color::rgba8(0xff, 0, 0, 0x40);
    spec.colors.set(Role::Orange, red);
    spec.terminal.set(TerminalColor::BrightRed, red);
    spec.terminal.set(TerminalColor::Background, red);
    spec.terminal.set(TerminalColor::SelectionForeground, red);
    spec.syntax.set(Token::Comment, red);
    spec.editor.set(EditorColor::Removed, tint);
    let theme = rikka_theme::Theme::from_spec(&spec);
    assert_eq!(theme.hue(Hue::Orange), red);
    assert_eq!(theme.ansi().colors[9], red);
    assert_eq!(theme.ansi().color(TerminalColor::Background), red);
    assert_eq!(theme.ansi().selection_foreground, red);
    assert_eq!(theme.syntax().color(Token::Comment), red);
    assert_eq!(theme.editor().color(EditorColor::Removed), tint);
}

#[test]
fn user_themes_save_with_free_slugs_and_stay_in_their_folder() {
    let dir = tempfile::tempdir().expect("create theme dir");
    let themes = UserThemes::at(dir.path().join("themes"));
    let registry = ThemeRegistry::embedded();
    let taken = &builtin_themes()[0];

    assert_eq!(themes.free_slug("My Theme!", &registry), "my-theme");
    assert_eq!(themes.free_slug("テーマ", &registry), "custom");
    assert_eq!(
        themes.free_slug(&taken.name, &registry),
        format!("{}-2", taken.slug)
    );

    let spec = ThemeSpec::new(
        "My Theme",
        themes.free_slug("My Theme", &registry),
        Variant::Dark,
        ThemeColors::new(Color::hex(0x101010), Color::hex(0x7aa2f7)),
    )
    .expect("valid slug");
    let path = themes.save(&spec, None).expect("theme saves");
    assert_eq!(path, themes.dir().join("my-theme.toml"));
    assert_eq!(
        ThemeSpec::from_path(&path).expect("saved theme reads"),
        spec
    );
    assert_eq!(themes.free_slug("My Theme", &registry), "my-theme-2");

    let outside = dir.path().join("elsewhere.toml");
    assert!(matches!(
        themes.save(&spec, Some(&outside)),
        Err(Error::NotUserTheme(_))
    ));
    assert!(matches!(
        themes.remove(&themes.dir().join("../themes/my-theme.toml")),
        Err(Error::NotUserTheme(_))
    ));
    themes.remove(&path).expect("theme removes");
    assert!(!path.exists());
}
