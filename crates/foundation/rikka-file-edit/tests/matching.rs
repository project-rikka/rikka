use rikka_file_edit::Edit;

use crate::support::Project;

#[test]
fn near_misses_match_by_tier_and_keep_unchanged_lines() {
    let cases: [(&str, &str, Edit, &str, &str); 5] = [
        (
            "trailing whitespace",
            "a  \nb\n",
            Edit::new("a\nb", "a\nc"),
            "a  \nc\n",
            "matched ignoring trailing whitespace",
        ),
        (
            "deeper indentation",
            "fn f() {\n        one();\n        two();\n}\n",
            Edit::new("one();\ntwo();", "one();\nthree();"),
            "fn f() {\n        one();\n        three();\n}\n",
            "matched ignoring indentation",
        ),
        (
            "shallower indentation",
            "a:\n  b\n  c\n",
            Edit::new("    b\n    c", "    b\n    d\n      e"),
            "a:\n  b\n  d\n    e\n",
            "matched ignoring indentation",
        ),
        (
            "typographic punctuation",
            "say(“hi” – now);\nend();\n",
            Edit::new("say(\"hi\" - now);\nend();", "say(\"hi\" - now);\nstop();"),
            "say(“hi” – now);\nstop();\n",
            "matched taking typographic quotes, dashes and spaces as their ASCII forms",
        ),
        (
            "every occurrence",
            "  x = 1;\n  y = 2;\n\n  x = 1;\n",
            Edit::new("x = 1;  \n", "x = 3;\n").everywhere(),
            "  x = 3;\n  y = 2;\n\n  x = 3;\n",
            "replaced 2 occurrences, matched ignoring trailing whitespace",
        ),
    ];
    for (case, written, edit, became, note) in cases {
        let project = Project::open();
        project.write_file("a.txt", written);

        let reported = project.edit("a.txt", vec![edit]).expect(case);

        assert_eq!(project.read_file("a.txt"), became, "{case}");
        assert!(reported.ends_with(note), "{case}: {reported}");
    }
}

#[test]
fn near_misses_still_need_one_match() {
    let cases: [(&str, &str, Edit, &str); 3] = [
        (
            "mixed indentation",
            "a\n\tb\n  c\n",
            Edit::new("a\n  b\n  c", "x"),
            "error: no_match",
        ),
        (
            "two indented copies",
            "  one();\n    one();\n",
            Edit::new("one();", "two();"),
            "occurs 2 times, at lines 1, 2.",
        ),
        (
            "fragment that only fits ignoring trailing space",
            "let x =1;\n",
            Edit::new("let x = ", "let y = "),
            "error: no_match",
        ),
    ];
    for (case, written, edit, reason) in cases {
        let project = Project::open();
        project.write_file("a.txt", written);

        let refused = project.edit("a.txt", vec![edit]).expect_err(case);

        assert!(refused.contains(reason), "{case}: {refused}");
        assert_eq!(project.read_file("a.txt"), written, "{case}");
    }
}

#[test]
fn numbered_text_is_told_apart_from_listing_rows() {
    let project = Project::open();
    project.write_file("people.tsv", "100000\tAlice\n");
    project.write_file("dates.txt", "due 01-01\n");

    project
        .edit(
            "people.tsv",
            vec![Edit::new("100000\tAlice", "100000\tBob")],
        )
        .expect("numbered rows that are in the file are text");
    let refused = project
        .edit("dates.txt", vec![Edit::new("2024-01-01", "x")])
        .expect_err("the date is not in the file");

    assert_eq!(project.read_file("people.tsv"), "100000\tBob\n");
    assert!(refused.starts_with("error: no_match"), "{refused}");
}
