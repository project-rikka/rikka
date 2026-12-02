use rikka_text_font::FontFile;
use rikka_text_shape::Direction;
use rikka_text_unicode::Script;

use crate::support::{Request, glyphs, shape_text, shape_with};
use rikka_test_fonts::loaded_font;

fn rtl(script: Script) -> Request<'static> {
    Request {
        script: Some(script),
        direction: Some(Direction::RightToLeft),
        ..Request::default()
    }
}

#[test]
fn clusters_are_offsets_from_base() {
    let data = loaded_font("NotoSans.ttf");
    let file = FontFile::new(data).unwrap();
    let font = file.face(0).unwrap();
    let face = rikka_text_shape::ShapeFace::new(font, rikka_text_font::Location::default());
    let mut buffer = rikka_text_shape::Buffer::new();
    buffer.push_str("héllo", 100);
    let properties = buffer.guess_properties();
    face.plan(&properties, &[]).shape(&mut buffer);
    let clusters: Vec<u32> = buffer
        .glyph_infos()
        .iter()
        .map(|info| info.cluster())
        .collect();
    assert_eq!(clusters, [100, 101, 103, 104, 105]);
}

#[test]
fn standard_ligatures_join_letters_unless_disabled() {
    let data = loaded_font("NotoSans.ttf");
    let ligated = shape_text(data, "fi");
    let separate = shape_with(
        data,
        "fi",
        &Request {
            features: "liga=0",
            ..Request::default()
        },
    );
    assert_eq!(ligated.len(), 1);
    assert_eq!(ligated[0].cluster, 0);
    assert_eq!(separate.len(), 2);
}

#[test]
fn arabic_letters_take_joining_forms() {
    let data = loaded_font("NotoSansArabic.ttf");
    let isolated = glyphs(&shape_with(data, "ب", &rtl(Script::Arabic)));
    let separated = glyphs(&shape_with(data, "ب ب ب", &rtl(Script::Arabic)));
    let joined = glyphs(&shape_with(data, "ببب", &rtl(Script::Arabic)));
    let space = glyphs(&shape_with(data, " ", &rtl(Script::Arabic)));
    let isolated_letters: Vec<u16> = separated
        .into_iter()
        .filter(|glyph| !space.contains(glyph))
        .collect();
    assert_eq!(
        isolated_letters,
        [isolated.clone(), isolated.clone(), isolated].concat()
    );
    assert_ne!(joined, isolated_letters);
}

#[test]
fn rtl_runs_mirror_brackets() {
    let data = loaded_font("NotoSansHebrew.ttf");
    let closing = shape_with(
        data,
        ")",
        &Request {
            script: Some(Script::Latin),
            ..Request::default()
        },
    )[0]
    .glyph;
    let mirrored = shape_with(data, "(", &rtl(Script::Hebrew))[0].glyph;
    assert_eq!(mirrored, closing);
}
