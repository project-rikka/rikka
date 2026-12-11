use rikka_test_property::{Source, check};
use rikka_text_unicode::{TextAnalysis, graphemes, properties};

const PIECES: [&str; 14] = [
    "abc ",
    "e\u{301}",
    "(\u{5d0}\u{5d1}) ",
    "\u{627}\u{644}\u{639}",
    "[\u{3042}\u{30fc}\u{6f22}]",
    "\u{1f469}\u{200d}\u{1f4bb}",
    "\u{1f1ef}\u{1f1f5}",
    "\u{915}\u{94d}\u{937}",
    "\u{e01}\u{e32}",
    "\u{202b}x\u{202c}",
    "\u{2067}1\u{2069}",
    "\r\n",
    "\u{2029}",
    "1.5",
];

fn text(source: &mut Source) -> String {
    source
        .vec(0..=16, |source| match source.chance(0.6) {
            true => source.pick(&PIECES).to_owned(),
            false => source.string(0..=4),
        })
        .concat()
}

#[test]
fn analysis_matches_decoded_properties() {
    check(text, |text| {
        let mut analysis = TextAnalysis::new();
        analysis.analyze(&text);
        let decoded: Vec<_> = text
            .char_indices()
            .map(|(offset, value)| (offset as u32, value, properties(value)))
            .collect();
        let analyzed: Vec<_> = analysis
            .characters()
            .iter()
            .map(|character| (character.offset, character.value, character.properties))
            .collect();
        assert_eq!(analyzed, decoded);
        assert_eq!(analysis.text_len(), text.len());
    });
}

#[test]
fn analyzed_graphemes_match_text() {
    check(text, |text| {
        let mut analysis = TextAnalysis::new();
        analysis.analyze(&text);
        let mut covered = 0;
        for run in analysis.script_runs() {
            assert_eq!(run.range.start, covered, "script runs tile {text:?}");
            covered = run.range.end;
            let decoded: Vec<_> = graphemes(&text[run.range.clone()])
                .map(|(offset, cluster)| (run.range.start + offset, cluster))
                .collect();
            let analyzed: Vec<_> = analysis.graphemes(&text, run.range).collect();
            assert_eq!(analyzed, decoded, "{text:?}");
        }
        assert_eq!(covered, text.len(), "script runs tile {text:?}");
    });
}
