use std::path::Path;

use rikka_xdg::Terminals;

fn terminal(exec: &str, extra: &str) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=Term\nExec={exec}\nCategories=System;TerminalEmulator;\n{extra}"
    )
}

fn layout(root: &Path) -> Terminals {
    Terminals::new(root.join("config"), root.join("data"))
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

#[test]
fn launch_spells_arguments_from_entry() {
    let cases: [(&str, &str, &[&str], Option<&str>); 4] = [
        (
            "a terminal without keys takes -e and runs in the folder",
            "",
            &["term", "-e", "htop", "-d", "5"],
            Some("/work"),
        ),
        (
            "declared keys are used and a valued key is joined",
            "X-TerminalArgExec=--\nX-TerminalArgDir=--dir=\nX-TerminalArgAppId=--class\n",
            &[
                "term",
                "--dir=/work",
                "--class",
                "top",
                "--",
                "htop",
                "-d",
                "5",
            ],
            None,
        ),
        (
            "an empty execution key passes the command as is",
            "X-TerminalArgExec=\n",
            &["term", "htop", "-d", "5"],
            Some("/work"),
        ),
        (
            "the older ExecArg key is still understood",
            "X-ExecArg=-x\n",
            &["term", "-x", "htop", "-d", "5"],
            Some("/work"),
        ),
    ];
    for (case, keys, argv, current_dir) in cases {
        let root = tempfile::tempdir().expect("a folder");
        lay_out(
            root.path(),
            &[("share/applications/term.desktop", terminal("term", keys))],
        );
        let terminal = layout(root.path()).preferred().expect("a terminal");
        let resolved = terminal
            .launch()
            .dir("/work")
            .app_id("top")
            .run(["htop", "-d", "5"])
            .resolve()
            .expect("a command");
        assert_eq!(resolved.argv, argv, "{case}");
        assert_eq!(
            resolved.current_dir.as_deref(),
            current_dir.map(Path::new),
            "{case}"
        );
    }
}
