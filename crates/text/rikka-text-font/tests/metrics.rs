use rikka_text_font::{Font, FontFile, Location, NameId, Tag};

#[test]
fn variable_metrics_match_static_instances() {
    let variable_data = rikka_test_fonts::font_bytes("InterVariable.ttf");
    let variable = Font::new(&variable_data).unwrap();
    let collection_data = rikka_test_fonts::font_bytes("Inter.ttc");
    let mut compared = 0;
    for face in FontFile::new(&collection_data).unwrap().faces() {
        let face = face.unwrap();
        let name = face.name().unwrap();
        if name.get(NameId::FAMILY).unwrap().contains("Display")
            || name.get(NameId::SUBFAMILY).unwrap().contains("Italic")
        {
            continue;
        }
        let weight = f32::from(face.os2().unwrap().weight_class());
        let location = variable.location([(Tag::new(b"wght"), weight)]);
        let varied = variable.metrics(&location);
        let fixed = face.metrics(&Location::default());
        for (what, a, b) in [
            ("ascender", varied.ascender, fixed.ascender),
            ("descender", varied.descender, fixed.descender),
            ("line gap", varied.line_gap, fixed.line_gap),
            (
                "underline position",
                varied.underline_position,
                fixed.underline_position,
            ),
            (
                "underline thickness",
                varied.underline_thickness,
                fixed.underline_thickness,
            ),
            (
                "strikeout position",
                varied.strikeout_position,
                fixed.strikeout_position,
            ),
            (
                "strikeout thickness",
                varied.strikeout_thickness,
                fixed.strikeout_thickness,
            ),
            (
                "x-height",
                varied.x_height.unwrap(),
                fixed.x_height.unwrap(),
            ),
            (
                "cap height",
                varied.cap_height.unwrap(),
                fixed.cap_height.unwrap(),
            ),
        ] {
            assert!((a - b).abs() <= 1.0, "{weight} {what}: {a} vs {b}");
        }
        compared += 1;
    }
    assert_eq!(compared, 9);
    let thin = variable.metrics(&variable.location([(Tag::new(b"wght"), 100.0)]));
    let black = variable.metrics(&variable.location([(Tag::new(b"wght"), 900.0)]));
    assert!(thin.underline_thickness < black.underline_thickness);
}
