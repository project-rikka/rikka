use rikka_nt_setup::Selection;

#[test]
fn only_what_programs_use_is_kept() {
    let selection = Selection::new("ja-JP");
    for (path, is_directory, is_kept) in [
        ("\\Windows", true, true),
        ("\\Windows\\System32\\kernel32.dll", false, true),
        ("\\Windows\\System32\\ja-JP", true, true),
        ("\\Windows\\System32\\en-US", true, true),
        ("\\Windows\\System32\\de-DE", true, false),
        ("\\Windows\\System32\\sr-Latn-RS", true, false),
        ("\\Windows\\System32\\es-419", true, false),
        ("\\Windows\\System32\\qps-plocm", true, false),
        ("\\Windows\\System32\\de-DE", false, true),
        ("\\Windows\\System32\\Com", true, true),
        ("\\Windows\\System32\\wbem", true, true),
        ("\\Windows\\System32\\Recovery", true, false),
        ("\\Windows\\WinSxS\\Manifests", true, true),
        (
            "\\Windows\\WinSxS\\amd64_microsoft.windows.common-controls_6595b64144ccf1df_6.0.1.2_none_00",
            true,
            true,
        ),
        (
            "\\Windows\\WinSxS\\x86_microsoft.windows.c..-controls.resources_6595b64144ccf1df_6.0.1.2_ja-jp_00",
            true,
            true,
        ),
        (
            "\\Windows\\WinSxS\\x86_microsoft.windows.c..-controls.resources_6595b64144ccf1df_6.0.1.2_de-de_00",
            true,
            false,
        ),
        (
            "\\Windows\\WinSxS\\amd64_microsoft-windows-shell32_31bf3856ad364e35_10.0.1.2_none_00",
            true,
            false,
        ),
        (
            "\\Windows\\WinSxS\\Manifests\\amd64_microsoft-windows-shell32_31bf3856ad364e35_10.0.1.2_none_00.manifest",
            false,
            false,
        ),
        (
            "\\Windows\\WinSxS\\amd64_microsoft-windows-servicingstack_31bf3856ad364e35_10.0.1.2_none_00",
            true,
            true,
        ),
        ("\\Windows\\System32\\DriverStore", true, false),
        ("\\Windows\\SystemApps", true, true),
        (
            "\\Windows\\SystemApps\\Microsoft.AAD.BrokerPlugin_cw5n1h2txyewy",
            true,
            true,
        ),
        (
            "\\Windows\\SystemApps\\Microsoft.AAD.BrokerPlugin_cw5n1h2txyewy\\AppxManifest.xml",
            false,
            true,
        ),
        (
            "\\Windows\\SystemApps\\Microsoft.LockApp_cw5n1h2txyewy",
            true,
            false,
        ),
        ("\\Windows\\SystemApps\\Shared\\WebView2SDK", true, true),
        ("\\Windows\\SystemApps\\Shared\\audio", true, false),
        ("\\Windows\\servicing\\TrustedInstaller.exe", false, true),
        ("\\Windows\\servicing\\Packages", true, false),
    ] {
        assert_eq!(selection.keeps(path, is_directory), is_kept, "{path}");
    }
}
