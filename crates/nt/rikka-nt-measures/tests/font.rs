use rikka_nt_measures::font::{GlyphFormat, Slopes, extended_metrics, file_sum, glyph_picture};

#[test]
fn letters_are_given_in_whole_words_without_what_follows_them() {
    let padded = [255, 0, 128, 0, 127, 255, 9, 9, 9, 9];
    let cases: [(usize, usize, GlyphFormat, &[u8]); 4] = [
        (3, 2, GlyphFormat::Bitmap, &[0xa0, 0, 0, 0, 0x20, 0, 0, 0]),
        (3, 2, GlyphFormat::Levels(64), &[64, 0, 32, 0, 0, 32, 64, 0]),
        (0, 0, GlyphFormat::Levels(16), &[]),
        (0, 3, GlyphFormat::Bitmap, &[]),
    ];
    for (width, height, format, expected) in cases {
        let picture = glyph_picture(&padded, width, height, format);
        assert_eq!(picture, expected, "{width}x{height} as {format:?}");
    }
}

#[test]
fn files_differ_by_their_order_too() {
    assert_eq!(file_sum(&[]), 0);
    assert_eq!(file_sum(&[1, 0, 0, 0]), 1);
    assert_eq!(file_sum(&[1, 0, 0, 0, 2, 0, 0, 0]), 259);
    assert_eq!(file_sum(&[2, 0, 0, 0, 1, 0, 0, 0]), 515);
    assert_eq!(file_sum(&[1, 0, 0, 0, 3]), 260);
}

#[test]
fn metrics_come_from_the_tables_of_the_font() {
    let mut os2 = vec![0; 96];
    for (at, value) in [(20, 700i16), (24, 480), (86, 1000), (88, 1400), (70, -400)] {
        os2[at..at + 2].copy_from_slice(&value.to_be_bytes());
    }
    let mut post = vec![0; 32];
    post[8..10].copy_from_slice(&(-150i16).to_be_bytes());
    let font = Slopes {
        height: 16,
        units_per_em: 2048,
        dots_per_inch: 96,
        kerning_pairs: 3,
    };
    let metrics = extended_metrics(font, &os2, &post);
    assert_eq!(metrics[..2], [52, 240]);
    assert_eq!(metrics[7..9], [1400, 1000]);
    assert_eq!(metrics[10], 400);
    assert_eq!([metrics[12], metrics[14], metrics[16]], [-480, 700, -150]);
    assert_eq!(metrics[24], 3);
    assert_eq!(extended_metrics(font, &[], &[])[7], 0);
}
