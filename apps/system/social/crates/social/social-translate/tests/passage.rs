use social_translate::{Passage, Piece, Role};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Mark {
    Bold,
    Mention,
    Link,
}

fn text(words: &str) -> Piece<Mark> {
    Piece::Text(words.to_owned())
}

#[test]
fn spans_nest_into_pieces_and_flatten_back() {
    let source = "hello @bob, see the docs";
    let passage = Passage::from_spans(
        source,
        [
            (0..10, Role::Style(Mark::Bold)),
            (6..10, Role::Keep(Mark::Mention)),
            (20..24, Role::Style(Mark::Link)),
        ],
    );
    assert_eq!(
        passage.paragraphs(),
        [vec![
            Piece::Marked {
                mark: Mark::Bold,
                pieces: vec![
                    text("hello "),
                    Piece::Kept {
                        mark: Mark::Mention,
                        text: "@bob".to_owned()
                    }
                ]
            },
            text(", see the "),
            Piece::Marked {
                mark: Mark::Link,
                pieces: vec![text("docs")]
            },
        ]]
    );
    assert_eq!(
        passage.flattened(),
        (
            source.to_owned(),
            vec![
                (0..10, Mark::Bold),
                (6..10, Mark::Mention),
                (20..24, Mark::Link)
            ]
        )
    );
}

#[test]
fn crossing_spans_split_and_keeps_stay_whole() {
    let source = "one two three four";
    let passage = Passage::from_spans(
        source,
        [
            (0..7, Role::Style(Mark::Bold)),
            (4..13, Role::Style(Mark::Link)),
            (10..16, Role::Keep(Mark::Mention)),
            (12..18, Role::Keep(Mark::Mention)),
        ],
    );
    let (text, spans) = passage.flattened();
    assert_eq!(text, source);
    assert_eq!(
        spans,
        [
            (0..7, Mark::Bold),
            (4..16, Mark::Link),
            (10..16, Mark::Mention)
        ]
    );
}

#[test]
fn wordless_passages_are_recognised() {
    let emoji: Passage<Mark> = Passage::plain("🎉🎉 123");
    assert_eq!(emoji.guess(), social_translate::Guess::Wordless);
    let mention_only = Passage::from_spans("@bob", [(0..4, Role::Keep(Mark::Mention))]);
    assert_eq!(mention_only.guess(), social_translate::Guess::Wordless);
    let edited: Passage<Mark> = Passage::plain("hello there");
    assert_ne!(
        edited.digest(),
        Passage::<Mark>::plain("hello there!").digest()
    );
    let linked = |mark: Mark| Passage::from_spans("see docs", [(4..8, Role::Style(mark))]);
    assert_ne!(linked(Mark::Link).digest(), linked(Mark::Bold).digest());
}
