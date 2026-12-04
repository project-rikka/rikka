use rikka_fuzzy::{Haystack, Needle, Score, best, byte_ranges, ranked};
use rikka_test_property::{Source, check};

const LETTERS: [char; 14] = [
    'a', 'b', 'A', 'B', 'x', '-', '_', '/', '.', ' ', 'ç', 'Ç', 'İ', 'ß',
];

fn word(source: &mut Source, len: std::ops::RangeInclusive<usize>) -> String {
    source
        .vec(len, |source| source.pick(&LETTERS))
        .into_iter()
        .filter(|letter| !letter.is_whitespace())
        .collect()
}

#[derive(Debug)]
struct Query {
    needle: String,
    smart: bool,
    candidate: String,
}

fn query(source: &mut Source) -> Query {
    let candidate: String = source
        .vec(0..=300, |source| source.pick(&LETTERS))
        .into_iter()
        .collect();
    Query {
        needle: source.vec(0..=3, |source| word(source, 1..=5)).join(" "),
        smart: source.bool(),
        candidate,
    }
}

fn fold(letter: char) -> char {
    letter.to_lowercase().next().unwrap_or(letter)
}

fn atoms(query: &Query) -> Vec<Vec<char>> {
    query
        .needle
        .split_whitespace()
        .map(|word| {
            let exact = query.smart && word.chars().any(char::is_uppercase);
            word.chars()
                .map(|letter| if exact { letter } else { fold(letter) })
                .collect::<Vec<_>>()
        })
        .collect()
}

fn atom_is_exact(query: &Query, atom: usize) -> bool {
    let word = query
        .needle
        .split_whitespace()
        .nth(atom)
        .unwrap_or_default();
    query.smart && word.chars().any(char::is_uppercase)
}

fn is_subsequence(atom: &[char], letters: &[char]) -> bool {
    let mut rest = letters.iter();
    atom.iter()
        .all(|wanted| rest.any(|letter| letter == wanted))
}

fn needle_of(query: &Query) -> Needle {
    match query.smart {
        true => Needle::with_smart_case(&query.needle),
        false => Needle::new(&query.needle),
    }
}

#[test]
fn scores_exactly_when_every_atom_is_a_subsequence_and_marks_matching_letters() {
    check(query, |query| {
        let needle = needle_of(&query);
        let exact: Vec<char> = query.candidate.chars().collect();
        let folded: Vec<char> = exact.iter().map(|letter| fold(*letter)).collect();
        let atoms = atoms(&query);
        let matches = atoms.iter().enumerate().all(|(index, atom)| {
            is_subsequence(
                atom,
                if atom_is_exact(&query, index) {
                    &exact
                } else {
                    &folded
                },
            )
        });
        let score = needle.score(&query.candidate);
        assert_eq!(score.is_some(), matches);
        let haystack = Haystack::new(&query.candidate);
        assert_eq!(needle.find(&haystack), score);
        let mut positions = Vec::new();
        assert_eq!(needle.positions(&haystack, &mut positions), score);
        let Some(score) = score else {
            assert!(positions.is_empty());
            return;
        };
        assert!(Score::new(f32::NEG_INFINITY) < score && score < Score::new(f32::INFINITY));
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(positions.iter().all(|&at| at < exact.len()));
        for &at in &positions {
            assert!(
                atoms.iter().enumerate().any(|(index, atom)| {
                    let letter = if atom_is_exact(&query, index) {
                        exact[at]
                    } else {
                        folded[at]
                    };
                    atom.contains(&letter)
                }),
                "position {at} marks a letter no atom has"
            );
        }
        if let [atom] = atoms.as_slice() {
            let letters = if atom_is_exact(&query, 0) {
                &exact
            } else {
                &folded
            };
            let marked: Vec<char> = positions.iter().map(|&at| letters[at]).collect();
            assert_eq!(&marked, atom);
        }
    });
}

#[test]
fn best_is_the_head_of_the_stable_ranking() {
    check(
        |source| {
            let scores = source.vec(0..=40, |source| source.int(-4..=4i8));
            (scores, source.int(0..=45usize))
        },
        |(scores, limit)| {
            let candidates = || {
                scores
                    .iter()
                    .enumerate()
                    .map(|(at, score)| (Score::new(f32::from(*score)), at))
            };
            let mut head = ranked(candidates());
            head.truncate(limit);
            assert_eq!(best(candidates(), limit), head);
        },
    );
}

fn positions(needle: &Needle, text: &str) -> Vec<usize> {
    let mut positions = Vec::new();
    needle
        .positions(&Haystack::new(text), &mut positions)
        .expect("needle matches");
    positions
}

#[test]
fn word_starts_and_runs_outrank_scattered_letters() {
    let needle = Needle::new("set");
    let ranked = best(
        ["closest", "rikka-settings", "s/e/t", "soft reset"]
            .into_iter()
            .filter_map(|candidate| Some((needle.score(candidate)?, candidate))),
        2,
    );

    let names: Vec<&str> = ranked.into_iter().map(|(_, name)| name).collect();
    assert_eq!(names, ["rikka-settings", "s/e/t"]);
}

#[test]
fn positions_follow_the_scored_alignment() {
    let needle = Needle::new("fb");

    assert_eq!(positions(&needle, "foo_bar"), [0, 4]);
    assert_eq!(positions(&needle, "fab/FooBar"), [4, 7]);
    assert_eq!(byte_ranges("naïve_ß", &[2, 3, 6]), [2..5, 7..9]);
}

#[test]
fn every_atom_must_match_in_any_order() {
    let needle = Needle::new("code visual");

    assert_eq!(
        positions(&needle, "Visual Studio Code"),
        [0, 1, 2, 3, 4, 5, 14, 15, 16, 17]
    );
    assert!(needle.score("Visual Studio").is_none());
}
