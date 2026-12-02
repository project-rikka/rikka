use std::path::Path;

use rikka_mime::MimeType;
use rikka_xdg::MimeApps;

const WEB: &str = "x-scheme-handler/https";

type Files = Vec<(&'static str, String)>;

fn mime(essence: &str) -> MimeType {
    MimeType::parse(essence).expect("a media type")
}

fn application(types: &str) -> String {
    format!("[Desktop Entry]\nType=Application\nName=App\nExec=app %u\nMimeType={types}\n")
}

fn hidden() -> String {
    "[Desktop Entry]\nType=Application\nName=App\nExec=app %u\nHidden=true\n".to_owned()
}

fn layout(root: &Path) -> MimeApps {
    MimeApps::new(root.join("config"), root.join("data"))
        .config_dirs([root.join("site")])
        .data_dirs([root.join("share")])
        .desktops(["Rikka"])
}

fn lay_out(root: &Path, files: &[(&str, String)]) {
    for (path, text) in files {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
        std::fs::write(path, text).expect("the file");
    }
}

fn installed() -> Files {
    vec![
        (
            "share/applications/one.desktop",
            application("x-scheme-handler/https;"),
        ),
        (
            "share/applications/two.desktop",
            application("x-scheme-handler/https;"),
        ),
        (
            "share/applications/plain.desktop",
            application("text/plain;"),
        ),
    ]
}

#[test]
fn default_follows_lookup_order() {
    let cases: [(&str, Files, Option<&str>); 10] = [
        (
            "the distribution's choice stands alone",
            vec![(
                "share/applications/mimeapps.list",
                "[Default Applications]\nx-scheme-handler/https=two.desktop\n".into(),
            )],
            Some("two.desktop"),
        ),
        (
            "the person's list outranks the distribution's",
            vec![
                (
                    "share/applications/mimeapps.list",
                    "[Default Applications]\nx-scheme-handler/https=two.desktop\n".into(),
                ),
                (
                    "config/mimeapps.list",
                    "[Default Applications]\nx-scheme-handler/https=one.desktop\n".into(),
                ),
            ],
            Some("one.desktop"),
        ),
        (
            "a desktop's own list outranks the plain one beside it",
            vec![
                (
                    "config/mimeapps.list",
                    "[Default Applications]\nx-scheme-handler/https=one.desktop\n".into(),
                ),
                (
                    "config/rikka-mimeapps.list",
                    "[Default Applications]\nx-scheme-handler/https=two.desktop\n".into(),
                ),
            ],
            Some("two.desktop"),
        ),
        (
            "another desktop's list is not read",
            vec![
                (
                    "config/mimeapps.list",
                    "[Default Applications]\nx-scheme-handler/https=one.desktop\n".into(),
                ),
                (
                    "config/gnome-mimeapps.list",
                    "[Default Applications]\nx-scheme-handler/https=two.desktop\n".into(),
                ),
            ],
            Some("one.desktop"),
        ),
        (
            "a program that is gone yields to the next in its list",
            vec![(
                "config/mimeapps.list",
                "[Default Applications]\nx-scheme-handler/https=gone.desktop;two.desktop;\n".into(),
            )],
            Some("two.desktop"),
        ),
        (
            "a default that cannot open the type yields to the next list",
            vec![
                (
                    "config/mimeapps.list",
                    "[Default Applications]\nx-scheme-handler/https=plain.desktop\n".into(),
                ),
                (
                    "site/mimeapps.list",
                    "[Default Applications]\nx-scheme-handler/https=two.desktop\n".into(),
                ),
            ],
            Some("two.desktop"),
        ),
        (
            "an added association lets a default open the type",
            vec![(
                "config/mimeapps.list",
                "[Default Applications]\nx-scheme-handler/https=plain.desktop\n\
                 [Added Associations]\nx-scheme-handler/https=plain.desktop;\n"
                    .into(),
            )],
            Some("plain.desktop"),
        ),
        (
            "without a default the most preferred association opens it",
            vec![(
                "site/mimeapps.list",
                "[Added Associations]\nx-scheme-handler/https=two.desktop;one.desktop;\n".into(),
            )],
            Some("two.desktop"),
        ),
        (
            "a removed association is no longer offered",
            vec![(
                "config/mimeapps.list",
                "[Removed Associations]\nx-scheme-handler/https=one.desktop;two.desktop;\n".into(),
            )],
            None,
        ),
        (
            "a hidden entry deletes the one it shadows",
            vec![
                ("data/applications/two.desktop", hidden()),
                (
                    "config/mimeapps.list",
                    "[Default Applications]\nx-scheme-handler/https=two.desktop;\n".into(),
                ),
            ],
            Some("one.desktop"),
        ),
    ];
    for (case, files, expected) in cases {
        let root = tempfile::tempdir().expect("a folder");
        lay_out(root.path(), &installed());
        lay_out(root.path(), &files);
        let associations = layout(root.path()).read();
        assert_eq!(
            associations
                .default_for(&mime(WEB))
                .map(|entry| entry.id.as_str()),
            expected,
            "{case}"
        );
    }
}
