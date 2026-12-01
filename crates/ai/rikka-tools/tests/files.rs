use rikka_llm::json;
use rikka_tools::{BASH, EDIT, VIEW, WRITE};

use crate::support::Project;

#[tokio::test]
async fn numbered_reads_feed_edits() {
    let project = Project::open();
    project.holds("src/a.rs", "fn a() {\n    one();\n}\n");

    let listed = project
        .call(BASH, json!({ "command": "cat -n src/a.rs" }))
        .await
        .expect("the file is listed");
    assert_eq!(
        listed.text(),
        "     1\tfn a() {\n     2\t    one();\n     3\t}"
    );

    let reply = project
        .call(
            EDIT,
            json!({
                "path": "src/a.rs",
                "edits": [
                    { "old_string": "    one();", "new_string": "    two();" },
                    { "old_string": "}\n", "new_string": "}\n\nfn b() {}\n" },
                ],
            }),
        )
        .await
        .expect("both edits apply");
    assert_eq!(
        project.read("src/a.rs"),
        "fn a() {\n    two();\n}\n\nfn b() {}\n"
    );
    assert!(
        reply
            .text()
            .starts_with("ok src/a.rs (5 lines, +2)\n     1\tfn a() {\n     2\t    two();\n"),
        "{}",
        reply.text()
    );

    let ambiguous = project
        .call(
            EDIT,
            json!({
                "path": "src/a.rs",
                "edits": [{ "old_string": "fn", "new_string": "pub fn" }],
            }),
        )
        .await
        .expect_err("the text occurs twice");
    assert!(
        ambiguous.contains("occurs 2 times, at lines 1, 5."),
        "{ambiguous}"
    );

    let steps = [
        (
            json!({ "old_string": "fn a() {", "old_string_end": "two();\n}", "new_string": "fn a() {}" }),
            "ok src/a.rs (3 lines, -2)\n",
        ),
        (
            json!({ "old_string": "fn ", "new_string": "pub fn ", "replace_all": true }),
            "ok src/a.rs (3 lines, +0); the edit replaced 2 occurrences\n",
        ),
    ];
    for (edit, summary) in steps {
        let reply = project
            .call(EDIT, json!({ "path": "src/a.rs", "edits": [edit] }))
            .await
            .expect(summary);
        assert!(reply.text().starts_with(summary), "{}", reply.text());
    }
    assert_eq!(project.read("src/a.rs"), "pub fn a() {}\n\npub fn b() {}\n");
}

#[tokio::test]
async fn invalid_edit_writes_nothing() {
    let project = Project::open();
    project.holds("a.txt", "one\n");

    for (input, expected) in [
        (json!({ "path": "a.txt" }), "missing field `edits`"),
        (
            json!({ "path": "a.txt", "old_string": "one", "new_string": "x" }),
            "unknown field `old_string`",
        ),
        (
            json!({ "path": "a.txt", "edits": [{ "old_string": "one" }] }),
            "missing field `new_string`",
        ),
        (
            json!({ "path": "a.txt", "edits": [{ "lines": ["1"], "text": "x" }] }),
            "unknown field `lines`",
        ),
        (
            json!({ "path": "a.txt", "edits": [{ "old_string": "one", "new_string": "x", "old_string_end": "e", "replace_all": true }] }),
            "invalid edit 1: old_string_end and replace_all cannot be set together",
        ),
        (
            json!({ "path": "a.txt", "edits": [{ "old_string": "two", "new_string": "x" }] }),
            "error: no_match a.txt: nothing was written.",
        ),
    ] {
        let refused = project
            .call(EDIT, input)
            .await
            .expect_err("the edit is refused");
        assert!(refused.contains(expected), "{expected} in {refused}");
        assert_eq!(project.read("a.txt"), "one\n");
    }
}

#[tokio::test]
async fn write_creates_parents_and_reports_overwrite() {
    let project = Project::open();

    let reply = project
        .call(
            WRITE,
            json!({ "path": "src/deep/new.rs", "content": "a\nb\n" }),
        )
        .await
        .expect("file should be written");
    assert_eq!(project.read("src/deep/new.rs"), "a\nb\n");
    assert!(reply.text().contains("2 lines"), "{}", reply.text());

    let reply = project
        .call(
            WRITE,
            json!({ "path": "src/deep/new.rs", "content": "c\n" }),
        )
        .await
        .expect("file should be written");
    assert!(
        reply.text().starts_with("Rewrote src/deep/new.rs"),
        "{}",
        reply.text()
    );
    assert_eq!(project.read("src/deep/new.rs"), "c\n");
}

#[tokio::test]
async fn writes_outside_project_are_rejected() {
    let project = Project::open();

    for (stem, input) in [
        (WRITE, json!({ "path": "../escaped.txt", "content": "x" })),
        (WRITE, json!({ "path": "/tmp/escaped.txt", "content": "x" })),
        (
            EDIT,
            json!({ "path": "../escaped.txt", "edits": [{ "old_string": "a", "new_string": "b" }] }),
        ),
    ] {
        let refused = project.call(stem, input).await.expect_err("it is outside");
        assert!(refused.contains("outside"), "{refused}");
    }
    assert!(!project.at("../escaped.txt").exists());
}

#[tokio::test]
async fn view_shows_pictures_and_refuses_the_rest() {
    let project = Project::open();
    std::fs::write(project.at("shot.png"), [0x89, b'P', b'N', b'G'])
        .expect("file should be written");
    project.holds("a.rs", "fn main() {}");
    std::fs::create_dir(project.at("shots")).expect("directory should be created");

    let reply = project
        .call(VIEW, json!({ "path": "shot.png" }))
        .await
        .expect("view should return the picture");
    assert_eq!(reply.text(), "shot.png, 4 bytes");
    assert_eq!(reply.displayed_images().len(), 1);

    for (path, expected) in [
        ("a.rs", "not a picture"),
        ("shots", "is a folder"),
        ("nowhere.png", "there is no file"),
    ] {
        let refused = project
            .call(VIEW, json!({ "path": path }))
            .await
            .expect_err("it is refused");
        assert!(refused.contains(expected), "{path}: {refused}");
    }
}
