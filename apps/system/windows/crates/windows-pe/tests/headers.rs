use windows_pe::{Error, Format, Machine, Pe, Subsystem};

use crate::support::{
    Builder, CONSOLE, DLL, EXECUTABLE, GUI, MACHINE_ARM64, MACHINE_X86, MACHINE_X86_64, PE32,
    PE32_PLUS, fixture,
};

type DamageCase = (&'static str, Box<dyn Fn(&mut Vec<u8>)>, Error);

struct Case {
    name: &'static str,
    magic: u16,
    machine: u16,
    subsystem: u16,
    characteristics: u16,
    clr: bool,
    expected: (Format, Machine, Subsystem, bool, bool),
}

#[test]
fn builder_images_report_their_headers() {
    let cases = [
        Case {
            name: "x86 console",
            magic: PE32,
            machine: MACHINE_X86,
            subsystem: CONSOLE,
            characteristics: EXECUTABLE,
            clr: false,
            expected: (
                Format::Pe32,
                Machine::X86,
                Subsystem::WindowsConsole,
                false,
                false,
            ),
        },
        Case {
            name: "arm64 gui",
            magic: PE32_PLUS,
            machine: MACHINE_ARM64,
            subsystem: GUI,
            characteristics: EXECUTABLE,
            clr: false,
            expected: (
                Format::Pe32Plus,
                Machine::Arm64,
                Subsystem::WindowsGui,
                false,
                false,
            ),
        },
        Case {
            name: "x64 dll",
            magic: PE32_PLUS,
            machine: MACHINE_X86_64,
            subsystem: GUI,
            characteristics: EXECUTABLE | DLL,
            clr: false,
            expected: (
                Format::Pe32Plus,
                Machine::X86_64,
                Subsystem::WindowsGui,
                true,
                false,
            ),
        },
        Case {
            name: "x86 dotnet",
            magic: PE32,
            machine: MACHINE_X86,
            subsystem: GUI,
            characteristics: EXECUTABLE,
            clr: true,
            expected: (
                Format::Pe32,
                Machine::X86,
                Subsystem::WindowsGui,
                false,
                true,
            ),
        },
        Case {
            name: "unknown machine",
            magic: PE32_PLUS,
            machine: 0x1c4,
            subsystem: 9,
            characteristics: EXECUTABLE,
            clr: false,
            expected: (
                Format::Pe32Plus,
                Machine::Other(0x1c4),
                Subsystem::Other(9),
                false,
                false,
            ),
        },
    ];
    for case in cases {
        let mut builder = Builder::new();
        builder.magic = case.magic;
        builder.machine = case.machine;
        builder.subsystem = case.subsystem;
        builder.characteristics = case.characteristics;
        builder.clr = case.clr;
        let image = builder.build();
        let pe = Pe::parse(&image).unwrap_or_else(|error| panic!("{}: {error}", case.name));
        let found = (
            pe.format(),
            pe.machine(),
            pe.subsystem(),
            pe.is_dll(),
            pe.is_dotnet(),
        );
        assert_eq!(found, case.expected, "{}", case.name);
    }
}

#[test]
fn compiled_images_report_their_headers() {
    let cases = [
        ("app.exe", Subsystem::WindowsGui, false),
        ("console.exe", Subsystem::WindowsConsole, false),
        ("lib.dll", Subsystem::WindowsConsole, true),
    ];
    for (name, subsystem, dll) in cases {
        let image = fixture(name);
        let pe = Pe::parse(&image).expect(name);
        assert_eq!(pe.machine(), Machine::X86_64, "{name}");
        assert_eq!(pe.format(), Format::Pe32Plus, "{name}");
        assert_eq!(pe.subsystem(), subsystem, "{name}");
        assert_eq!(pe.is_dll(), dll, "{name}");
        assert!(!pe.is_dotnet(), "{name}");
        assert!(pe.overlay().is_none(), "{name}");
        assert!(pe.section(".text").is_some(), "{name}");
    }
    let image = fixture("app.exe");
    let pe = Pe::parse(&image).unwrap();
    assert!(pe.section(".rsrc").is_some());
    assert!(pe.section(".text").unwrap().is_executable());
}

#[test]
fn overlay_starts_after_the_last_section() {
    let mut builder = Builder::new();
    builder.overlay = b"payload bytes".to_vec();
    let image = builder.build();
    let pe = Pe::parse(&image).unwrap();
    let overlay = pe.overlay().expect("overlay");
    assert_eq!(overlay.data, b"payload bytes");
    assert_eq!(overlay.offset + overlay.data.len(), image.len());
}

#[test]
fn overlay_excludes_the_certificate() {
    let mut builder = Builder::new();
    builder.overlay = b"payload".to_vec();
    builder.certificate = vec![0xaa; 24];
    let image = builder.build();
    let overlay = Pe::parse(&image).unwrap().overlay().expect("overlay");
    assert_eq!(overlay.data, b"payload");
}

#[test]
fn certificate_alone_is_no_overlay() {
    let mut builder = Builder::new();
    builder.certificate = vec![0xaa; 24];
    let image = builder.build();
    assert!(Pe::parse(&image).unwrap().overlay().is_none());
}

#[test]
fn damaged_headers_are_refused() {
    let valid = Builder::new().build();
    let lfanew = 0x80;
    let optional = lfanew + 24;
    let cases: [DamageCase; 8] = [
        ("empty", Box::new(|image| image.clear()), Error::NotPe),
        (
            "elf",
            Box::new(|image| image[..2].copy_from_slice(b"\x7fE")),
            Error::NotPe,
        ),
        (
            "short dos header",
            Box::new(|image| image.truncate(0x20)),
            Error::Truncated { what: "DOS header" },
        ),
        (
            "pe offset out of range",
            Box::new(|image| image[0x3c..0x40].copy_from_slice(&u32::MAX.to_le_bytes())),
            Error::PeSignature,
        ),
        (
            "bad signature",
            Box::new(move |image| image[lfanew] = b'X'),
            Error::PeSignature,
        ),
        (
            "rom image",
            Box::new(move |image| {
                image[optional..optional + 2].copy_from_slice(&0x107u16.to_le_bytes())
            }),
            Error::OptionalHeader { magic: 0x107 },
        ),
        (
            "too many sections",
            Box::new(move |image| {
                image[lfanew + 6..lfanew + 8].copy_from_slice(&u16::MAX.to_le_bytes())
            }),
            Error::Sections { count: u16::MAX },
        ),
        (
            "cut section table",
            Box::new(move |image| image.truncate(optional + 240 + 20)),
            Error::Truncated {
                what: "section table",
            },
        ),
    ];
    for (name, damage, expected) in cases {
        let mut image = valid.clone();
        damage(&mut image);
        assert_eq!(Pe::parse(&image).err(), Some(expected), "{name}");
    }
}
