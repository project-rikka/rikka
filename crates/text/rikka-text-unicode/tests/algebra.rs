use rikka_test_property::{Source, check};
use rikka_text_unicode::{
    BaseDirection, Bidi, Level, LineBreaks, TextAnalysis, WordRule, WordSegments, graphemes,
    is_nfc, is_nfd, line_breaks, logical_to_visual, nfc, nfc_into, nfd, nfd_into, nfkc, nfkc_into,
    nfkd, nfkd_into, visual_to_logical, word_segments,
};

const PIECES: [&str; 12] = [
    "a",
    "e\u{301}",
    "\u{1100}\u{1161}\u{11a8}",
    "\u{d55c}",
    "\u{1f1ef}\u{1f1f5}",
    "\u{1f469}\u{200d}\u{1f4bb}",
    "\u{5d0}\u{5d1} ",
    "\u{627}\u{644}",
    "\u{e01}\u{e32}\u{e23}",
    "\r\n",
    "\u{fb01}",
    "1.5",
];

fn text(source: &mut Source) -> String {
    source
        .vec(0..=12, |source| match source.chance(0.5) {
            true => source.pick(&PIECES).to_owned(),
            false => source.string(0..=4),
        })
        .concat()
}

fn assert_tiles(text: &str, pieces: impl Iterator<Item = (usize, usize)>) {
    let mut at = 0;
    for (start, len) in pieces {
        assert_eq!(start, at, "pieces of {text:?} leave a gap or overlap");
        assert!(len > 0, "an empty piece in {text:?}");
        assert!(text.is_char_boundary(start + len));
        at = start + len;
    }
    assert_eq!(at, text.len(), "pieces of {text:?} stop early");
}

#[test]
fn graphemes_and_words_tile_the_text_and_clusters_stand_alone() {
    check(text, |text| {
        assert_tiles(
            &text,
            graphemes(&text).map(|(start, cluster)| (start, cluster.len())),
        );
        for (_, cluster) in graphemes(&text) {
            assert_eq!(graphemes(cluster).count(), 1, "{cluster:?} splits alone");
        }
        for segments in [
            word_segments(&text),
            WordSegments::new(&text, WordRule::Code),
            WordSegments::untailored(&text),
        ] {
            assert_tiles(
                &text,
                segments.map(|segment| (segment.start, segment.text.len())),
            );
        }
    });
}

#[test]
fn line_breaks_rise_on_char_boundaries_and_end_the_text() {
    check(text, |text| {
        for breaks in [line_breaks(&text), LineBreaks::untailored(&text)] {
            let offsets: Vec<usize> = breaks.map(|line_break| line_break.offset).collect();
            assert!(
                offsets.windows(2).all(|pair| pair[0] < pair[1]),
                "{offsets:?}"
            );
            assert!(
                offsets
                    .iter()
                    .all(|&offset| offset > 0 && text.is_char_boundary(offset))
            );
            assert_eq!(
                offsets.last().copied(),
                (!text.is_empty()).then_some(text.len())
            );
        }
    });
}

#[test]
fn normalization_forms_are_idempotent_and_absorb_each_other() {
    check(text, |text| {
        let (composed, decomposed) = (nfc(&text), nfd(&text));
        let (compatible, compatible_decomposed) = (nfkc(&text), nfkd(&text));
        assert_eq!(nfc(&composed), composed);
        assert_eq!(nfd(&decomposed), decomposed);
        assert_eq!(nfkc(&compatible), compatible);
        assert_eq!(nfkd(&compatible_decomposed), compatible_decomposed);
        assert_eq!(nfc(&decomposed), composed);
        assert_eq!(nfd(&composed), decomposed);
        assert_eq!(nfkc(&compatible_decomposed), compatible);
        assert_eq!(nfkd(&composed), compatible_decomposed);
        assert!(is_nfc(&composed) && is_nfd(&decomposed));
        assert_eq!(is_nfc(&text), composed == text);
        assert_eq!(is_nfd(&text), decomposed == text);
        let into = |normalize: fn(&str, &mut String)| {
            let mut output = String::from("kept");
            normalize(&text, &mut output);
            output
        };
        assert_eq!(into(nfc_into), format!("kept{composed}"));
        assert_eq!(into(nfd_into), format!("kept{decomposed}"));
        assert_eq!(into(nfkc_into), format!("kept{compatible}"));
        assert_eq!(into(nfkd_into), format!("kept{compatible_decomposed}"));
    });
}

#[test]
fn bidi_levels_stay_in_bounds_and_reorderings_are_inverse_permutations() {
    check(
        |source| {
            let direction = source.pick(&[
                BaseDirection::Auto,
                BaseDirection::LeftToRight,
                BaseDirection::RightToLeft,
            ]);
            let levels = source.vec(0..=24, |source| source.int(0..=Level::MAX));
            (text(source), direction, levels)
        },
        |(text, direction, numbers)| {
            let mut analysis = TextAnalysis::new();
            analysis.analyze(&text);
            let mut bidi = Bidi::new();
            bidi.analyze(&analysis, direction);
            assert_eq!(bidi.levels().len(), text.len());
            assert!(
                bidi.levels()
                    .iter()
                    .all(|level| level.number() <= Level::MAX)
            );
            if direction == BaseDirection::RightToLeft && !text.is_empty() {
                assert!(
                    bidi.paragraphs()
                        .iter()
                        .all(|paragraph| paragraph.level.number() == 1)
                );
            }
            let levels: Vec<Level> = numbers.iter().map(|&n| Level::new(n).unwrap()).collect();
            for levels in [bidi.levels(), levels.as_slice()] {
                let (mut visual, mut logical) = (Vec::new(), Vec::new());
                visual_to_logical(levels, &mut visual);
                logical_to_visual(levels, &mut logical);
                let mut sorted = visual.clone();
                sorted.sort_unstable();
                assert!(sorted.iter().copied().eq(0..levels.len()), "{visual:?}");
                for (position, &index) in visual.iter().enumerate() {
                    assert_eq!(logical[index], position);
                }
            }
        },
    );
}
