use rikka_proton_mail::{Comparator, Condition, SieveScript, SimpleFilter};

fn samples() -> Vec<SimpleFilter> {
    vec![
        SimpleFilter::all()
            .when(Condition::subject(
                Comparator::Contains,
                ["invoice", "receipt"],
            ))
            .file_into("Archive")
            .mark_read(),
        SimpleFilter::any()
            .when(Condition::sender(Comparator::Starts, ["boss"]))
            .when(Condition::recipient(Comparator::Ends, ["@team.test"]).negated())
            .when(Condition::has_attachments().negated())
            .file_into("Work/Reports")
            .file_into("Important")
            .mark_starred()
            .auto_reply("<p>I am away until \"Monday\"</p>"),
        SimpleFilter::all()
            .when(Condition::subject(
                Comparator::Starts,
                ["50% * off \\ now?"],
            ))
            .when(Condition::sender(Comparator::Is, ["deals@shop.test"]))
            .when(Condition::subject(Comparator::Matches, ["sale*week?"]))
            .file_into("Spam"),
    ]
}

#[test]
fn simple_filter_serializes_like_proton() {
    let script = samples()[0].to_sieve();

    for expected in [
        r#"require ["include", "environment", "variables", "relational", "comparator-i;ascii-numeric", "spamtest"];"#,
        r#"require ["fileinto", "imap4flags"];"#,
        r#"if allof (environment :matches "vnd.proton.spam-threshold" "*","#,
        r#"if allof (header :comparator "i;unicode-casemap" :contains "Subject" ["invoice", "receipt"])"#,
        r#"    fileinto "Archive";"#,
        r#"    addflag "\\Seen";"#,
    ] {
        assert!(script.contains(expected), "{expected}\n---\n{script}");
    }
}

#[test]
fn sieve_errors_report_position() {
    let script = SieveScript::parse(
        "# comment\r\nrequire [\"vacation\"];\r\n/* block\r\ncomment */\r\n\
         vacation :days 7 text:\r\nline one\r\n..dotted\r\n.\r\n;\r\n",
    )
    .unwrap();
    let vacation = &script.commands()[1];
    assert_eq!(vacation.name(), "vacation");
    assert_eq!(
        vacation
            .arguments()
            .last()
            .and_then(|argument| argument.strings()),
        Some(vec!["line one\r\n.dotted\r\n"])
    );

    let broken = [
        ("if header :is \"Subject\" \"x\" { fileinto \"a\" }", 1, 44),
        ("require \"fileinto\";\nfileinto \"open", 2, 15),
        ("if anyof (true, ) { stop; }", 1, 17),
    ];
    for (source, line, column) in broken {
        let error = SieveScript::parse(source).expect_err(source);
        assert_eq!(
            (error.line(), error.column()),
            (line, column),
            "{source}: {error}"
        );
    }

    let advanced = [
        "require \"fileinto\";\nif size :over 100K { discard; }",
        "if header :is \"Subject\" \"a\" { fileinto \"x\"; } else { fileinto \"y\"; }",
        "if header :regex \"Subject\" \"^a\" { stop; }",
    ];
    for source in advanced {
        assert!(SimpleFilter::from_sieve(source).is_none(), "{source}");
    }
}
