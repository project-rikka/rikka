use std::path::Path;

use rikka_xdg::DesktopEntry;

const TERMINAL: &str = "\
[Desktop Entry]
Type=Application
Name=Terminal
GenericName=Terminal Emulator
Comment=Use the command line
Keywords=shell;prompt;command line;
Categories=System;TerminalEmulator;
MimeType=x-scheme-handler/ssh;
Exec=foot %U
Icon=utilities-terminal
";

fn parsed(text: &str) -> Option<DesktopEntry> {
    DesktopEntry::parse("test.desktop", Path::new("/x/test.desktop"), text, &[])
}

#[test]
fn reads_application_entry() {
    let entry = parsed(TERMINAL).expect("a listable application");
    assert_eq!(entry.name, "Terminal");
    assert_eq!(entry.generic_name.as_deref(), Some("Terminal Emulator"));
    assert_eq!(entry.keywords, ["shell", "prompt", "command line"]);
    assert_eq!(entry.categories, ["System", "TerminalEmulator"]);
    assert_eq!(entry.exec, "foot %U");
    assert!(entry.handles("x-scheme-handler/ssh"));
    assert!(!entry.terminal);
    assert!(!entry.no_display);
}

#[test]
fn uses_matching_translation() {
    let text = "\
[Desktop Entry]
Type=Application
Exec=foot
Name=Terminal
Name[ja]=端末
Comment=Command line
";
    let path = Path::new("/x/t.desktop");
    let japanese = DesktopEntry::parse("t.desktop", path, text, &["ja".to_owned()]).unwrap();
    assert_eq!(japanese.name, "端末");
    assert_eq!(
        japanese.comment.as_deref(),
        Some("Command line"),
        "a key with no translation falls back to the plain one"
    );
    assert_eq!(
        DesktopEntry::parse("t.desktop", path, text, &["fr".to_owned()])
            .unwrap()
            .name,
        "Terminal"
    );
}

#[test]
fn reads_the_gpu_preference_with_the_standard_key_first() {
    let cases: [(&str, bool); 6] = [
        ("", false),
        ("PrefersNonDefaultGPU=true\n", true),
        ("PrefersNonDefaultGPU=false\n", false),
        ("X-KDE-RunOnDiscreteGpu=true\n", true),
        (
            "PrefersNonDefaultGPU=false\nX-KDE-RunOnDiscreteGpu=true\n",
            false,
        ),
        (
            "PrefersNonDefaultGPU=true\nX-KDE-RunOnDiscreteGpu=false\n",
            true,
        ),
    ];
    for (keys, expected) in cases {
        let text = format!("[Desktop Entry]\nType=Application\nName=Game\nExec=game\n{keys}");
        let entry = parsed(&text).expect("a listable application");
        assert_eq!(entry.prefers_non_default_gpu, expected, "{keys:?}");
    }
}
