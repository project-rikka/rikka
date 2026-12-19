use discord_markdown::ansi::{Painted, Run, Style, paint};

fn run(range: std::ops::Range<usize>, style: Style) -> Run {
    Run { range, style }
}

#[test]
fn colours_follow_discords_sgr_subset() {
    let cases = [
        (
            "plain",
            Painted {
                text: "plain".to_owned(),
                runs: vec![],
            },
        ),
        (
            "\u{1b}[31mred\u{1b}[0m done",
            Painted {
                text: "red done".to_owned(),
                runs: vec![run(
                    0..3,
                    Style {
                        foreground: Some(1),
                        ..Style::default()
                    },
                )],
            },
        ),
        (
            "\u{1b}[1;4;30;45mx\u{1b}[22my",
            Painted {
                text: "xy".to_owned(),
                runs: vec![
                    run(
                        0..1,
                        Style {
                            foreground: Some(8),
                            background: Some(13),
                            bold: true,
                            underline: true,
                        },
                    ),
                    run(
                        1..2,
                        Style {
                            foreground: Some(8),
                            background: Some(13),
                            bold: false,
                            underline: true,
                        },
                    ),
                ],
            },
        ),
        (
            "\u{1b}[2Ja\u{1b}[37m\u{1b}[37mb\u{1b}",
            Painted {
                text: "ab".to_owned(),
                runs: vec![run(
                    1..2,
                    Style {
                        foreground: Some(7),
                        ..Style::default()
                    },
                )],
            },
        ),
        (
            "\u{1b}[34mあい\u{1b}[mう",
            Painted {
                text: "あいう".to_owned(),
                runs: vec![run(
                    0..6,
                    Style {
                        foreground: Some(4),
                        ..Style::default()
                    },
                )],
            },
        ),
    ];
    for (source, expected) in cases {
        assert_eq!(paint(source), expected, "{source:?}");
    }
}
