use rikka_file_edit::Edit;

use crate::support::Project;

type Edits = fn(&Project) -> Vec<Edit>;
type Change = fn(&Project);

fn numbers(count: usize) -> String {
    (1..=count).map(|n| format!("{n}\n")).collect()
}

#[test]
fn earlier_anchors_follow_unchanged_lines() {
    type Case = (&'static str, Edits, Change, &'static str, &'static str);
    let cases: [Case; 4] = [
        (
            "own edit above",
            |p| vec![p.lines("a.txt", 10, 10, "TEN")],
            |p| {
                p.edit("a.txt", vec![p.after("a.txt", 3, "x\ny")])
                    .expect("it shifts the lines below");
            },
            "10→12",
            "1\n2\n3\nx\ny\n4\n5\n6\n7\n8\n9\nTEN\n11\n12\n",
        ),
        (
            "formatter elsewhere",
            |p| {
                vec![
                    p.lines("a.txt", 2, 3, "TWO\nTHREE"),
                    p.after("a.txt", 10, "after ten"),
                ]
            },
            |p| p.write_file("a.txt", &numbers(12).replace("\n6\n", "\nsix\nseven\n")),
            "10→11",
            "1\nTWO\nTHREE\n4\n5\nsix\nseven\n7\n8\n9\n10\nafter ten\n11\n12\n",
        ),
        (
            "lines removed above",
            |p| vec![p.before("a.txt", 9, "before nine")],
            |p| p.write_file("a.txt", "1\n2\n6\n7\n8\n9\n10\n11\n12\n"),
            "9→6",
            "1\n2\n6\n7\n8\nbefore nine\n9\n10\n11\n12\n",
        ),
        (
            "no move",
            |p| vec![p.lines("a.txt", 2, 2, "TWO")],
            |p| p.write_file("a.txt", &numbers(12).replace("\n11\n", "\neleven\n")),
            "",
            "1\nTWO\n3\n4\n5\n6\n7\n8\n9\n10\neleven\n12\n",
        ),
    ];
    for (case, edits, change, moved, became) in cases {
        let project = Project::open();
        project.write_file("a.txt", &numbers(12));
        let earlier = edits(&project);
        change(&project);

        let summary = project.edit("a.txt", earlier).expect(case);

        assert_eq!(project.read_file("a.txt"), became, "{case}");
        match moved.is_empty() {
            true => assert!(!summary.contains("moved"), "{case}: {summary}"),
            false => assert!(
                summary.ends_with(&format!(", anchors from an earlier read moved: {moved}")),
                "{case}: {summary}"
            ),
        }
    }
}

const RUST: &str = "fn one() {\n    let a = 1;\n}\n\nfn two() {\n    let b = 2;\n}\n";

#[test]
fn earlier_anchors_refuse_changed_surroundings() {
    type Case = (&'static str, &'static str, &'static str, Edits, Change);
    let cases: [Case; 6] = [
        (
            "anchored line changed",
            "a.txt",
            "1\n2\n3\n4\n5\n",
            |p| vec![p.lines("a.txt", 3, 3, "THREE")],
            |p| p.write_file("a.txt", "0\n1\n2\nthree\n4\n5\n"),
        ),
        (
            "range interior changed",
            "a.txt",
            "1\n2\n3\n4\n5\n",
            |p| vec![p.lines("a.txt", 2, 4, "x")],
            |p| p.write_file("a.txt", "0\n1\n2\nthree\n4\n5\n"),
        ),
        (
            "insertion gap filled",
            "a.txt",
            "1\n2\n3\n4\n5\n",
            |p| vec![p.after("a.txt", 3, "x")],
            |p| p.write_file("a.txt", "0\n1\n2\n3\nnew\n4\n5\n"),
        ),
        (
            "repeated line lost a neighbour",
            "a.txt",
            "a\n}\nb\n}\nc\n",
            |p| vec![p.lines("a.txt", 2, 2, "};")],
            |p| p.write_file("a.txt", "z\nA\n}\nb\n}\nc\n"),
        ),
        (
            "enclosing item renamed",
            "a.rs",
            RUST,
            |p| vec![p.lines("a.rs", 2, 2, "    let a = 10;")],
            |p| {
                p.write_file(
                    "a.rs",
                    &format!("// x\n{}", RUST.replace("fn one", "fn uno")),
                )
            },
        ),
        (
            "file rewritten",
            "a.txt",
            "1\n2\n3\n4\n5\n",
            |p| vec![p.lines("a.txt", 2, 2, "TWO")],
            |p| p.write_file("a.txt", "five\nfour\nthree\ntwo\none\n"),
        ),
    ];
    for (case, path, written, edits, change) in cases {
        let project = Project::open();
        project.write_file(path, written);
        let earlier = edits(&project);
        change(&project);
        let changed = project.read_file(path);

        let refused = project.edit(path, earlier).expect_err(case);

        assert!(
            refused.starts_with(&format!("error: stale_anchor {path}: nothing was written.")),
            "{case}: {refused}"
        );
        assert!(
            refused.contains("is from an earlier read, and the lines around it changed since."),
            "{case}: {refused}"
        );
        assert_eq!(project.read_file(path), changed, "{case}");
    }
}

#[test]
fn refused_earlier_anchor_shows_where_its_lines_went() {
    let project = Project::open();
    project.write_file("a.txt", &numbers(40));
    let thirty = project.lines("a.txt", 30, 30, "THIRTY");
    let added: String = (1..=20).map(|n| format!("new {n}\n")).collect();
    project.write_file(
        "a.txt",
        &format!("{added}{}", numbers(40).replace("\n30\n", "\nthirty\n")),
    );

    let refused = project
        .edit("a.txt", vec![thirty])
        .expect_err("line 30 changed");

    assert!(refused.contains("\tthirty\n"), "{refused}");
}

#[test]
fn anchors_from_two_reads_are_not_rebased() {
    let project = Project::open();
    project.write_file("a.txt", &numbers(12));
    let ten = project.lines("a.txt", 10, 10, "TEN");
    project
        .edit("a.txt", vec![project.after("a.txt", 3, "x")])
        .expect("it shifts the lines below");
    let x = project.lines("a.txt", 4, 4, "X");

    let refused = project.edit("a.txt", vec![ten, x]).expect_err("two reads");

    assert!(
        refused.contains("is not line 10 as it reads now."),
        "{refused}"
    );
    assert_eq!(
        project.read_file("a.txt"),
        "1\n2\n3\nx\n4\n5\n6\n7\n8\n9\n10\n11\n12\n"
    );
}
