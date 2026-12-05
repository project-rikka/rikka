use windows_pe::{InstallerKind, Launcher, Pe, SilentInstall};

use crate::support::{Builder, Key, Resource, fixture};

const OLE_SIGNATURE: &[u8] = &[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];

fn overlay(data: &[u8]) -> Builder {
    let mut builder = Builder::new();
    builder.overlay = [&[0u8; 512][..], data, &[0u8; 64]].concat();
    builder
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

#[test]
fn installers_are_recognised_by_their_signatures() {
    let mut burn = Builder::new();
    burn.sections.push((".wixburn", vec![1; 32]));
    let mut inno_resource = Builder::new();
    inno_resource
        .resources
        .push(Resource::new(10, 11111, 0, b"rDlPtS02\x87eVx".to_vec()));
    let mut inno_loader_only = Builder::new();
    inno_loader_only
        .resources
        .push(Resource::new(10, 11111, 0, b"nope".to_vec()));
    let mut shield_section = Builder::new();
    shield_section
        .sections
        .push((".rdata", wide("InstallShield Wizard")));
    let mut shield_ascii = Builder::new();
    shield_ascii
        .sections
        .push((".rdata", b"ISSetup InstallShield".to_vec()));
    let mut nsis_banner = Builder::new();
    nsis_banner
        .sections
        .push((".rdata", b" Nullsoft Install System v3.08".to_vec()));
    let mut iexpress = Builder::new();
    iexpress.resources.push(Resource {
        kind: Key::Id(10),
        name: Key::Name("CABINET"),
        language: 0,
        data: vec![1; 8],
    });
    let mut signed = Builder::new();
    signed.certificate = b"PK\x03\x04 inside the signature".to_vec();

    let cases: Vec<(&str, Builder, InstallerKind)> = vec![
        ("plain", Builder::new(), InstallerKind::Unknown),
        ("burn", burn, InstallerKind::WixBurn),
        (
            "nsis header",
            overlay(b"\x00\x00\x00\x00\xef\xbe\xad\xdeNullsoftInst\x01"),
            InstallerKind::Nsis,
        ),
        ("nsis banner", nsis_banner, InstallerKind::Nsis),
        ("inno table", inno_resource, InstallerKind::InnoSetup),
        (
            "inno bare resource",
            inno_loader_only,
            InstallerKind::Unknown,
        ),
        (
            "inno data",
            overlay(b"Inno Setup Setup Data (6.2.2) (u)"),
            InstallerKind::InnoSetup,
        ),
        ("shield wide", shield_section, InstallerKind::InstallShield),
        ("shield ascii", shield_ascii, InstallerKind::InstallShield),
        (
            "msi wrapper",
            overlay(OLE_SIGNATURE),
            InstallerKind::MsiWrapper,
        ),
        (
            "seven zip",
            overlay(b"7z\xbc\xaf\x27\x1c\x00\x04"),
            InstallerKind::SevenZipSfx,
        ),
        (
            "seven zip config",
            overlay(b";!@Install@!UTF-8!\nTitle=x"),
            InstallerKind::SevenZipSfx,
        ),
        ("cab", overlay(b"MSCF\0\0\0\0rest"), InstallerKind::CabSfx),
        ("iexpress", iexpress, InstallerKind::CabSfx),
        ("zip", overlay(b"PK\x03\x04\x14\x00"), InstallerKind::ZipSfx),
        (
            "signature region is not scanned",
            signed,
            InstallerKind::Unknown,
        ),
    ];
    for (name, builder, expected) in cases {
        let image = builder.build();
        let pe = Pe::parse(&image).unwrap();
        assert_eq!(pe.installer(), expected, "{name}");
        assert_eq!(InstallerKind::detect(&image), expected, "{name}");
    }
}

#[test]
fn nsis_beats_embedded_archives() {
    let image = overlay(b"\xef\xbe\xad\xdeNullsoftInst7z\xbc\xaf\x27\x1c").build();
    assert_eq!(InstallerKind::detect(&image), InstallerKind::Nsis);
}

#[test]
fn compiled_programs_are_not_installers() {
    for name in ["app.exe", "console.exe", "lib.dll"] {
        assert_eq!(
            InstallerKind::detect(&fixture(name)),
            InstallerKind::Unknown,
            "{name}"
        );
    }
}

#[test]
fn msi_files_are_recognised_by_the_compound_file_signature() {
    let mut msi = OLE_SIGNATURE.to_vec();
    msi.extend_from_slice(&[0; 504]);
    assert_eq!(InstallerKind::detect(&msi), InstallerKind::Msi);
    assert_eq!(
        InstallerKind::detect(&OLE_SIGNATURE[..4]),
        InstallerKind::Unknown
    );
}

#[test]
fn other_bytes_are_unknown() {
    for bytes in [&b""[..], b"MZ", b"hello", b"PK\x03\x04"] {
        assert_eq!(InstallerKind::detect(bytes), InstallerKind::Unknown);
    }
}

#[test]
fn silent_arguments_are_data() {
    let executable = |arguments| {
        Some(SilentInstall {
            launcher: Launcher::Executable,
            arguments,
        })
    };
    let cases: [(InstallerKind, Option<SilentInstall>); 10] = [
        (InstallerKind::Unknown, None),
        (InstallerKind::Nsis, executable(&["/S"])),
        (
            InstallerKind::InnoSetup,
            executable(&["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-"]),
        ),
        (InstallerKind::InstallShield, executable(&["/s", "/v/qn"])),
        (
            InstallerKind::WixBurn,
            executable(&["/quiet", "/norestart"]),
        ),
        (
            InstallerKind::Msi,
            Some(SilentInstall {
                launcher: Launcher::Msiexec,
                arguments: &["/qn", "/norestart"],
            }),
        ),
        (InstallerKind::MsiWrapper, None),
        (InstallerKind::SevenZipSfx, executable(&["-y"])),
        (InstallerKind::ZipSfx, None),
        (InstallerKind::CabSfx, executable(&["/Q", "/R:N"])),
    ];
    for (kind, expected) in cases {
        assert_eq!(kind.silent_install(), expected, "{kind:?}");
    }
}
