const KNOWN_FOLDERS: &[(&str, &str)] = &[
    ("905E63B6-C1BF-494E-B29C-65B732D3D21A", "%ProgramFiles%"),
    (
        "7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E",
        "%ProgramFiles(x86)%",
    ),
    ("F38BF404-1D43-42F2-9305-67DE0B28FC23", "%SystemRoot%"),
    (
        "1AC14E77-02E7-4E5D-B744-2EB1AE5198B7",
        "%SystemRoot%\\System32",
    ),
    (
        "D65231B0-B2F1-4857-A4CE-A8E7C6EA7D27",
        "%SystemRoot%\\SysWOW64",
    ),
    ("62AB5D82-FDC1-4DC3-A9DD-070D1D495D97", "%ProgramData%"),
    ("F1B32785-6FBA-4FCF-9D55-7B8E7F157091", "%LocalAppData%"),
    ("3EB685DB-65F9-4CF6-A03A-E3EF65729F3D", "%AppData%"),
    ("5E6C858F-0E22-4760-9AFE-EA3317B67173", "%UserProfile%"),
    (
        "B4BFCC3A-DB2C-424C-B029-7FE99A87C641",
        "%UserProfile%\\Desktop",
    ),
    (
        "FDD39AD0-238F-46AF-ADB4-6C85480369C7",
        "%UserProfile%\\Documents",
    ),
    (
        "374DE290-123F-4565-9164-39C4925E467B",
        "%UserProfile%\\Downloads",
    ),
    (
        "0762D272-C50A-4BB0-A382-697DCD729B80",
        "%SystemDrive%\\Users",
    ),
    ("C4AA340D-F20F-4863-AFEF-F87EF2E6BA25", "%PUBLIC%\\Desktop"),
    (
        "625B53C3-AB48-4EC1-BA1F-A1EF4146FC19",
        "%AppData%\\Microsoft\\Windows\\Start Menu",
    ),
    (
        "A77F5D77-2E2B-44C3-A6A2-ABA601054A51",
        "%AppData%\\Microsoft\\Windows\\Start Menu\\Programs",
    ),
    (
        "A4115719-D62E-491D-AA7C-E74B8BE3B067",
        "%ProgramData%\\Microsoft\\Windows\\Start Menu",
    ),
    (
        "0139D44E-6AFE-49F2-8690-3DAFCAE6FFB8",
        "%ProgramData%\\Microsoft\\Windows\\Start Menu\\Programs",
    ),
];

pub(crate) fn path_template(id: &str) -> Option<&'static str> {
    KNOWN_FOLDERS
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(id))
        .map(|(_, template)| *template)
}
