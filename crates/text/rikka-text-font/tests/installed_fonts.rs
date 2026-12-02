use rikka_text_font::FontFile;

const FONT_EXTENSIONS: [&str; 4] = ["ttf", "otf", "ttc", "otc"];

#[test]
fn every_installed_font_parses_without_panicking() {
    let mut faces = 0;
    let files = rikka_test_fonts::font_files().iter().filter(|path| {
        path.extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                FONT_EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str())
            })
    });
    for path in files {
        let data = std::fs::read(path).unwrap();
        let file = FontFile::new(&data).unwrap();
        for face in file.faces() {
            let font = face.unwrap();
            assert!(font.glyph_count() > 0, "{}", path.display());
            faces += 1;
        }
    }
    assert!(faces > 200);
}
