use rikka_file_edit::{Edit, Line};

use crate::support::Project;

#[test]
fn edit_writes_file_and_reports_excerpt() {
    let project = Project::open();
    project.write_file("a.txt", "one\ntwo\nthree\nfour\nfive\n");

    let outcome = project
        .apply("a.txt", vec![Edit::new("two\nthree", "TWO\nTHREE\nEXTRA")])
        .expect("it is applied");

    assert_eq!(
        project.read_file("a.txt"),
        "one\nTWO\nTHREE\nEXTRA\nfour\nfive\n"
    );
    assert_eq!(outcome.summary, "ok a.txt (6 lines, +1)");
    assert_eq!(outcome.excerpt.to_string(), project.listing("a.txt"));
}

#[test]
fn edits_match_file_before_call() {
    type Edits = fn() -> Vec<Edit>;
    let cases: [(&str, Edits, &str); 7] = [
        (
            "one line",
            || vec![Edit::new("2", "two")],
            "1\ntwo\n3\n4\n5\n",
        ),
        (
            "lines deleted",
            || vec![Edit::new("2\n3\n4\n", "")],
            "1\n5\n",
        ),
        (
            "lines inserted",
            || vec![Edit::new("2\n", "2\nx\ny\n")],
            "1\n2\nx\ny\n3\n4\n5\n",
        ),
        (
            "end of file",
            || vec![Edit::new("5", "5\n6")],
            "1\n2\n3\n4\n5\n6\n",
        ),
        (
            "trailing newline",
            || vec![Edit::new("2", "two\n")],
            "1\ntwo\n\n3\n4\n5\n",
        ),
        (
            "several in any order",
            || {
                vec![
                    Edit::new("5", "five"),
                    Edit::new("1\n", "1\na\nb\n"),
                    Edit::new("3\n4\n", ""),
                ]
            },
            "1\na\nb\n2\nfive\n",
        ),
        (
            "touching edits",
            || vec![Edit::new("2\n", "two\n"), Edit::new("3", "three")],
            "1\ntwo\nthree\n4\n5\n",
        ),
    ];
    for (case, edits, became) in cases {
        let project = Project::open();
        project.write_file("a", "1\n2\n3\n4\n5\n");

        project.apply("a", edits()).expect(case);

        assert_eq!(project.read_file("a"), became, "{case}");
    }
}

#[test]
fn extents_choose_what_is_replaced() {
    let cases: [(&str, &str, Edit, &str, &str); 3] = [
        (
            "inside a line",
            "let x = compute(1, 2);\n",
            Edit::new("compute(1, 2)", "compute(3)"),
            "let x = compute(3);\n",
            "ok a.txt (1 lines, +0)",
        ),
        (
            "every occurrence",
            "a(1);\nb();\na(2);\n",
            Edit::new("a(", "z(").everywhere(),
            "z(1);\nb();\nz(2);\n",
            "ok a.txt (3 lines, +0); the edit replaced 2 occurrences",
        ),
        (
            "through an end",
            "fn a() {\n    one();\n    two();\n}\n\nfn b() {}\n",
            Edit::new("fn a() {", "fn a() {}").through("two();\n}"),
            "fn a() {}\n\nfn b() {}\n",
            "ok a.txt (3 lines, -3)",
        ),
    ];
    for (case, written, edit, became, summary) in cases {
        let project = Project::open();
        project.write_file("a.txt", written);

        let reported = project.edit("a.txt", vec![edit]).expect(case);

        assert_eq!(project.read_file("a.txt"), became, "{case}");
        assert_eq!(reported, summary, "{case}");
    }
}

#[test]
fn rejected_edit_writes_nothing() {
    type Edits = fn() -> Vec<Edit>;
    let cases: [(Edits, &str); 10] = [
        (|| vec![Edit::new("three", "x")], "error: no_match"),
        (
            || vec![Edit::new("one", "x")],
            "The edit's old_string occurs 2 times, at lines 1, 3.",
        ),
        (
            || vec![Edit::new("one\ntwo", "x"), Edit::new("two\none", "y")],
            "Edits 1 and 2 both change line 2.",
        ),
        (
            || vec![Edit::new("two", "     2\ttwo")],
            "error: listing_prefix",
        ),
        (
            || vec![Edit::new("     2\ttwo", "TWO")],
            "error: listing_prefix",
        ),
        (|| vec![Edit::new("two", "two")], "error: unchanged"),
        (|| vec![Edit::new("", "x")], "error: empty_old_string"),
        (
            || vec![Edit::new("one", "x").through("o")],
            "The edit's span fits 2 ways: old_string at lines 1, old_string_end after it at lines 2, 3.",
        ),
        (
            || vec![Edit::new("two", "x").through("one\ntwo")],
            "The edit's old_string_end does not occur after old_string: old_string is at lines 2, old_string_end at lines 1.",
        ),
        (
            || vec![Edit::new("one", "x").everywhere(), Edit::new("zero", "y")],
            "Edit 2's old_string is not in the file",
        ),
    ];
    for (edits, reason) in cases {
        let project = Project::open();
        project.write_file("a.txt", "one\ntwo\none\n");

        let refused = project.edit("a.txt", edits()).expect_err(reason);

        assert!(refused.contains(reason), "{reason} in {refused}");
        assert!(refused.contains("nothing was written"), "{refused}");
        assert_eq!(project.read_file("a.txt"), "one\ntwo\none\n");
    }

    let project = Project::open();
    project.write_file("a.txt", "one\n");
    let empty = project.edit("a.txt", Vec::new()).expect_err("no edits");
    assert!(empty.contains("error: empty"), "{empty}");
    let missing = project
        .edit("nowhere.rs", vec![Edit::new("a", "b")])
        .expect_err("it is not there");
    assert!(missing.contains("not_found"), "{missing}");
}

#[test]
fn unmatched_edit_shows_closest_lines() {
    let project = Project::open();
    let numbered: String = (1..=20).map(|n| format!("line {n}\n")).collect();
    project.write_file("a.txt", &numbered);
    project.write_file("b.txt", "a\n\tb\n");

    let refused = project
        .edit(
            "a.txt",
            vec![Edit::new("line 10\nline 11 changed\nline 12", "x")],
        )
        .expect_err("it is not in the file");
    let respaced = project
        .edit("b.txt", vec![Edit::new("a\n    b", "a\nc")])
        .expect_err("the indentation differs within it");

    for expected in [
        "error: no_match a.txt: nothing was written.\nThe edit's old_string is not in the file.",
        "Its line 2 differs from line 11:\n  old_string: line 11 changed\n        file: line 11\n",
        "Lines 10-12 read:\n",
        "     8\tline 8\n",
        "    14\tline 14\n",
        "Copy old_string exactly from these lines.",
    ] {
        assert!(refused.contains(expected), "{expected} in {refused}");
    }
    assert!(
        respaced.contains("  old_string: \"    b\"\n        file: \"\\tb\""),
        "{respaced}"
    );
}

#[test]
fn edit_excerpt_shows_context_lines() {
    let project = Project::open();
    let numbers: String = (1..=30).map(|n| format!("{n}\n")).collect();
    project.write_file("a.txt", &numbers);

    let outcome = project
        .apply(
            "a.txt",
            vec![
                Edit::new("12\n", "c\nd\ne\nf\ng\nh\ni\n"),
                Edit::new("26\n", ""),
            ],
        )
        .expect("it is applied");

    let shown: Vec<String> = outcome
        .excerpt
        .to_string()
        .lines()
        .map(|row| row.trim().to_owned())
        .collect();
    assert_eq!(
        shown,
        [
            "10\t10", "11\t11", "12\tc", "13\td", "…", "17\th", "18\ti", "19\t13", "20\t14", "…",
            "30\t24", "31\t25", "32\t27", "33\t28",
        ]
    );
}

#[test]
fn edit_keeps_line_endings() {
    let project = Project::open();
    project.write_file("windows.txt", "one\r\ntwo\r\n");
    project.write_file("unix.txt", "one\ntwo\n");
    project.write_file("mixed.txt", "one\r\ntwo\nthree\r\nfour\n");
    project.write_file("open.txt", "one\ntwo");
    project.write_file("inserted.txt", "one\r\ntwo\nthree\r\n");
    project.write_file("stray.txt", "a\r\r\nb\n");

    let edits: [(&str, Vec<Edit>); 6] = [
        (
            "windows.txt",
            vec![Edit::new("two", "TWO\r\nAND"), Edit::new("one", "ONE")],
        ),
        ("unix.txt", vec![Edit::new("two", "TWO\r\nAND")]),
        (
            "mixed.txt",
            vec![Edit::new("one\ntwo\nthree", "ONE\nTWO\nTHREE")],
        ),
        ("open.txt", vec![Edit::new("two", "two\nthree")]),
        (
            "inserted.txt",
            vec![Edit::new("one\n", "one\nafter\nbefore\n")],
        ),
        ("stray.txt", vec![Edit::new("b", "c")]),
    ];
    for (path, edits) in edits {
        project.edit(path, edits).expect(path);
    }

    assert_eq!(project.read_file("windows.txt"), "ONE\r\nTWO\r\nAND\r\n");
    assert_eq!(project.read_file("unix.txt"), "one\nTWO\nAND\n");
    assert_eq!(
        project.read_file("mixed.txt"),
        "ONE\r\nTWO\nTHREE\r\nfour\n"
    );
    assert_eq!(project.read_file("open.txt"), "one\ntwo\nthree");
    assert_eq!(
        project.read_file("inserted.txt"),
        "one\r\nafter\r\nbefore\r\ntwo\nthree\r\n"
    );
    assert_eq!(project.read_file("stray.txt"), "a\r\r\nc\n");
}

#[test]
fn change_reports_hunks() {
    let project = Project::open();
    let numbers: String = (1..=16).map(|n| format!("{n}\n")).collect();
    project.write_file("a.txt", &numbers);

    let outcome = project
        .apply(
            "a.txt",
            vec![
                Edit::new("\n2\n", "\nTWO\n"),
                Edit::new("16\n", "SIXTEEN\n"),
            ],
        )
        .expect("it is applied");

    assert_eq!(outcome.change.path, "a.txt");
    assert_eq!((outcome.change.added, outcome.change.removed), (2, 2));
    assert_eq!(
        outcome.change.hunks.len(),
        2,
        "changes far apart are two hunks"
    );
    assert!(
        outcome.change.hunks[0]
            .lines
            .contains(&Line::Removed("2".to_owned()))
    );
    assert!(
        outcome.change.hunks[0]
            .lines
            .contains(&Line::Added("TWO".to_owned()))
    );
}

#[test]
fn parallel_edits_to_one_file_all_land() {
    let project = Project::open();
    let slots: String = (0..8).map(|n| format!("slot {n}\n")).collect();
    project.write_file("a.txt", &slots);

    std::thread::scope(|scope| {
        for n in 0..8 {
            let project = &project;
            scope.spawn(move || {
                project
                    .edit(
                        "a.txt",
                        vec![Edit::new(format!("slot {n}\n"), format!("slot {n} done\n"))],
                    )
                    .expect("each edit finds its own line")
            });
        }
    });

    let done: String = (0..8).map(|n| format!("slot {n} done\n")).collect();
    assert_eq!(project.read_file("a.txt"), done);
}
