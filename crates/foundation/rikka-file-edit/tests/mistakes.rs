use rikka_file_edit::Edit;

use crate::support::Project;

const USES: &str = "use a::One;\nuse b::Two;\nuse c::Three;\n";

#[test]
fn rejects_echoed_neighbour_line() {
    let cases: [(Edit, &str, &str); 4] = [
        (
            Edit::new("use b::Two;", "use a::One;\nuse d::Four;"),
            "The edit's new_string for line 2 begins with line 1, which stays above it:",
            "or start old_string at line 1",
        ),
        (
            Edit::new("use a::One;", "use z::Zero;\nuse b::Two;"),
            "The edit's new_string for line 1 ends with line 2, which stays below it:",
            "or end old_string with line 2",
        ),
        (
            Edit::new(
                "use a::One;\nuse b::Two;",
                "use z::Zero;\nuse y::Nine;\nuse c::Three;",
            ),
            "The edit's new_string for lines 1-2 ends with line 3, which stays below it:",
            "or end old_string with line 3",
        ),
        (
            Edit::new("use b::Two;\n", "use b::Two;\nuse c::Three;\n"),
            "The edit's new_string for line 2 ends with line 3, which stays below it:",
            "Leave line 3 out of new_string",
        ),
    ];
    for (edit, expected, advice) in cases {
        let project = Project::open();
        project.write_file("uses.txt", USES);

        let refused = project.edit("uses.txt", vec![edit]).expect_err(expected);

        assert!(
            refused.starts_with("error: echoed_line uses.txt: nothing was written."),
            "{refused}"
        );
        assert!(refused.contains(expected), "{refused}");
        assert!(refused.contains(advice), "{refused}");
        assert!(refused.contains("     2\tuse b::Two;"), "{refused}");
        assert_eq!(project.read_file("uses.txt"), USES);
    }
}

#[test]
fn allows_intended_neighbour_repeats() {
    type Edits = fn() -> Vec<Edit>;
    let cases: [(&str, Edits, &str); 5] = [
        (
            "x();\nx();\ny();\n",
            || vec![Edit::new("x();\ny();", "x();\nz();")],
            "x();\nx();\nz();\n",
        ),
        (
            USES,
            || vec![Edit::new("use b::Two;", "use b::Two;\nuse b::Two;")],
            "use a::One;\nuse b::Two;\nuse b::Two;\nuse c::Three;\n",
        ),
        (
            USES,
            || {
                vec![
                    Edit::new("use a::One;", "use z::Zero;"),
                    Edit::new("use b::Two;", "use a::One;\nuse b::Two;"),
                ]
            },
            "use z::Zero;\nuse a::One;\nuse b::Two;\nuse c::Three;\n",
        ),
        (
            USES,
            || {
                vec![Edit::new(
                    "use a::One;\nuse b::Two;",
                    "use a::One;\nuse d::Four;\nuse b::Two;",
                )]
            },
            "use a::One;\nuse d::Four;\nuse b::Two;\nuse c::Three;\n",
        ),
        (
            "a {\n}\n}\n",
            || vec![Edit::new("a {\n}", "a {\n}\n}")],
            "a {\n}\n}\n}\n",
        ),
    ];
    for (written, edits, became) in cases {
        let project = Project::open();
        project.write_file("a.txt", written);

        project.edit("a.txt", edits()).expect(became);

        assert_eq!(project.read_file("a.txt"), became);
    }
}

const RUST: &str = "fn one() {\n    let a = 1;\n}\n\nfn two() {\n    let b = 2;\n}\n";

#[test]
fn rejects_edit_that_breaks_syntax() {
    let cases: [(&str, &str, Edit, &str); 6] = [
        (
            "a.rs",
            RUST,
            Edit::new("    let a = 1;", "    let a = 10;\n}"),
            "rust that no longer parses",
        ),
        (
            "a.rs",
            RUST,
            Edit::new("    let a = 1;\n}", "    let a = 10;"),
            "rust that no longer parses",
        ),
        (
            "a.rs",
            RUST,
            Edit::new("}\n\n", ""),
            "- 1 `{` more than `}`\n",
        ),
        (
            "a.json",
            "{\n  \"a\": 1,\n  \"b\": 2\n}\n",
            Edit::new("\"b\": 2", "\"b\": 2,"),
            "json that no longer parses",
        ),
        (
            "a.comp",
            "void main() {\n    x = f(1);\n}\n",
            Edit::new("f(1);", "f(1;"),
            "1 `(` more than `)`",
        ),
        (
            "a.comp",
            "void main() {\n    x = 1;\n}\n",
            Edit::new("    x = 1;\n}\n", "    x = 1;\n"),
            "1 `{` more than `}`",
        ),
    ];
    for (path, written, edit, expected) in cases {
        let project = Project::open();
        project.write_file(path, written);

        let refused = project.edit(path, vec![edit]).expect_err(expected);

        assert!(
            refused.starts_with(&format!(
                "error: broken_syntax {path}: nothing was written."
            )),
            "{refused}"
        );
        assert!(refused.contains(expected), "{refused}");
        let (proposed, _) = refused
            .split_once("They read now:\n")
            .expect("the current lines are shown");
        assert!(
            proposed.contains("The changed places would read:\n"),
            "{refused}"
        );
        assert_eq!(project.read_file(path), written);
    }
}

#[test]
fn broken_file_rejects_only_new_errors() {
    let project = Project::open();
    project.write_file("a.rs", RUST);
    project
        .edit(
            "a.rs",
            vec![
                Edit::new("let a = 1;", "let a = 10;"),
                Edit::new(
                    "    let b = 2;\n}\n",
                    "    let b = 2;\n}\n\nfn three() {}\n",
                ),
            ],
        )
        .expect("it still parses");
    assert_eq!(
        project.read_file("a.rs"),
        "fn one() {\n    let a = 10;\n}\n\nfn two() {\n    let b = 2;\n}\n\nfn three() {}\n"
    );

    project.write_file("a.cu", "void f(char c) {\n}\n");
    project
        .edit(
            "a.cu",
            vec![Edit::new(
                "void f(char c) {\n",
                "void f(char c) {\n    if (c == '(') { g(\"{\"); }\n",
            )],
        )
        .expect("brackets inside literals are not counted");

    let broken = "fn one() {\n    let a = ;\n}\n\nfn two() {\n    let b = 2;\n}\n";
    project.write_file("b.rs", broken);
    project
        .edit("b.rs", vec![Edit::new("let b = 2;", "let b = 20;")])
        .expect("it breaks nothing more");
    let refused = project
        .edit("b.rs", vec![Edit::new("let b = 20;", "let b = ;")])
        .expect_err("it breaks a second place");
    assert!(refused.contains("broken_syntax"), "{refused}");
    project
        .edit("b.rs", vec![Edit::new("let a = ;", "let a = 1;")])
        .expect("it mends the first place");
    assert_eq!(project.read_file("b.rs"), RUST.replace("b = 2", "b = 20"));
}
