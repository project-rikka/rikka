use rikka_text_catalog::{FaceMatch, FallbackRequest};

use crate::support::{family, matched, query, session};

fn inter() -> FaceMatch {
    matched(&query(&["Inter"]))
}

fn fallback_family(primary: FaceMatch, cluster: &str) -> &'static str {
    family(
        session()
            .fallback(&FallbackRequest::new(primary, cluster))
            .face(),
    )
}

#[test]
fn complex_scripts_fall_back_to_noto() {
    let primary = inter();
    for (cluster, expected) in [
        ("ع", "Noto Sans Arabic"),
        ("لا", "Noto Sans Arabic"),
        ("क्ष", "Noto Sans Devanagari"),
        ("กำ", "Noto Sans Thai"),
        ("ᱚ", "Noto Sans Ol Chiki"),
        ("ⵜ", "Noto Sans Tifinagh"),
        ("Ꭰ", "Noto Sans Cherokee"),
        ("ሀ", "Noto Sans Ethiopic"),
        ("א", "Noto Sans Hebrew"),
    ] {
        assert_eq!(fallback_family(primary, cluster), expected, "{cluster}");
    }
}

#[test]
fn emoji_presentation_prefers_color_faces() {
    let primary = inter();
    for cluster in [
        "😀",
        "☺\u{FE0F}",
        "👨\u{200D}👩\u{200D}👧",
        "👍🏽",
        "🇯🇵",
        "1\u{FE0F}\u{20E3}",
        "🏴\u{E0067}\u{E0062}\u{E0065}\u{E006E}\u{E0067}\u{E007F}",
    ] {
        let found = session().fallback(&FallbackRequest::new(primary, cluster));
        let face = session().face(found.face());
        assert!(
            face.is_color(),
            "{cluster:?} fell back to {}",
            face.family()
        );
        assert_eq!(face.family(), "Noto Color Emoji");
    }
}
