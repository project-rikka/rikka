mod queue;

use social_download::file_stem;

#[test]
fn file_stem_keeps_title_and_id_without_path_separators() {
    assert_eq!(
        file_stem("AC/DC: Live? <2026>", "dQw4w9WgXcQ"),
        "AC_DC_ Live_ _2026_ [dQw4w9WgXcQ]"
    );
}

#[test]
fn file_stem_falls_back_to_id_for_empty_titles() {
    assert_eq!(file_stem(" ... ", "BV17x411w7KC"), "BV17x411w7KC");
}
