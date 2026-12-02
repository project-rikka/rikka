use rikka_theme::{Error, ThemeRegistry, ThemeSpec, Variant, builtin_themes};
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
    assert_eq!(spec.colors.accent, Color::rgb8(0x12, 0x34, 0x56));
    let lens = spec.lens.expect("named lens");
    assert_eq!(lens.bevel(), 20.0);
    assert_eq!(lens.depth(), 50.0);
    assert_eq!(lens.refraction_strength(), 0.5);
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
    let report = registry.load_dir(dir.path()).expect("theme dir loads");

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
    assert_eq!(registry.len(), builtin_themes().len() + 1);

    let mut empty = ThemeRegistry::new();
    let report = empty
        .load_dir(dir.path().join("missing"))
        .expect("missing dir loads empty");
    assert!(report.loaded.is_empty() && report.errors.is_empty());
    assert!(empty.is_empty());
}
