use rikka_nt_image::{
    Directory, FlatImage, Headers, Image, LibraryBuilder, LibraryExport, Machine, Protection,
    Resources, Subsystem, WrappedSection, WrapperBuilder,
};

#[test]
fn written_library_reads_back() {
    for machine in [Machine::X86, Machine::X64] {
        let export = |name, ordinal, byte| LibraryExport {
            name,
            ordinal,
            code: vec![byte; 5],
        };
        let library = LibraryBuilder::new(machine, "sample.dll", vec![0xc3])
            .exports([
                export(Some("Second"), 7, 2),
                export(Some("First"), 5, 1),
                export(None, 6, 3),
            ])
            .imports("kernel32.dll", &["Sleep", "ExitProcess"])
            .version([32, 0, 16, 2085])
            .build();
        let flat = Image::parse(&library.bytes).unwrap().flatten().unwrap();
        assert_eq!(flat.headers().machine, machine);
        let exports = flat.exports().unwrap();
        for (name, byte) in [("First", 1), ("Second", 2)] {
            let at = exports.find(name).unwrap().unwrap() as usize;
            assert_eq!(flat.bytes()[at..at + 5], [byte; 5], "{name}");
        }
        let needed = flat.imported_libraries().unwrap();
        let [needed] = &needed[..] else {
            panic!("one library is imported, not {needed:?}");
        };
        assert_eq!(needed.name, "kernel32.dll");
        let resources = Resources::of(flat.bytes(), flat.headers()).unwrap();
        let version = resources.find(16, Some(1)).unwrap();
        let numbers = version[40..].as_chunks::<4>().0.iter().take(4);
        let numbers: Vec<_> = numbers.map(|number| u32::from_le_bytes(*number)).collect();
        assert_eq!(numbers, [0xfeef_04bd, 0x1_0000, 32 << 16, 16 << 16 | 2085]);
        assert_eq!(library.imports_at.len(), 2);
        let name_at = library.imports_at.iter().map(|at| {
            let at = *at as usize;
            let name = u32::from_le_bytes(flat.bytes()[at..at + 4].try_into().unwrap());
            &flat.bytes()[name as usize + 2..]
        });
        for (bytes, name) in name_at.zip(["Sleep", "ExitProcess"]) {
            assert!(bytes.starts_with(name.as_bytes()), "{name}");
        }
    }
}

#[test]
fn only_code_or_an_entry_point_makes_an_image_runnable() {
    const OPTIONAL_HEADER: usize = 24;
    const CODE_SIZE: usize = 4;
    const ENTRY_POINT: usize = 16;
    let library = LibraryBuilder::new(Machine::X86, "sample.dll", vec![0xc3]).build();
    let pe = u32::from_le_bytes(library.bytes[0x3c..0x40].try_into().unwrap()) as usize;
    for (code_size, entry_point, contains_code) in
        [(0u32, 0u32, false), (0x200, 0, true), (0, 0x1000, true)]
    {
        let mut bytes = library.bytes.clone();
        for (at, value) in [(CODE_SIZE, code_size), (ENTRY_POINT, entry_point)] {
            let at = pe + OPTIONAL_HEADER + at;
            bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        let headers = Headers::parse(&bytes).unwrap();
        assert_eq!(
            headers.contains_code(),
            contains_code,
            "{code_size:#x} bytes of code, entry at {entry_point:#x}"
        );
    }
}

#[test]
fn exports_go_to_other_libraries() {
    for machine in [Machine::X86, Machine::X64] {
        let export = |name| LibraryExport {
            name: Some(name),
            ordinal: name.len() as u16,
            code: vec![0xc3],
        };
        let library = LibraryBuilder::new(machine, "sample.dll", vec![0xc3])
            .exports([export("Stays"), export("Goes"), export("Follows")])
            .build();
        let mut flat = Image::parse(&library.bytes).unwrap().flatten().unwrap();
        let stays = flat.exports().unwrap().find("Stays").unwrap();
        for (name, to) in [("Goes", "other.Goes"), ("Follows", "third.Name")] {
            flat.forward(name, to).unwrap();
        }
        assert!(flat.forward("Missing", "other.Missing").is_err());
        let flat = FlatImage::from_bytes(flat.bytes().to_vec()).unwrap();
        let (start, len) = flat.headers().directory(Directory::Export).unwrap();
        let exports = flat.exports().unwrap();
        assert_eq!(exports.find("Stays").unwrap(), stays);
        for (name, to) in [("Goes", "other.Goes\0"), ("Follows", "third.Name\0")] {
            let at = exports.find(name).unwrap().unwrap();
            assert!((start..start + len).contains(&at), "{name}");
            assert!(
                flat.bytes()[at as usize..].starts_with(to.as_bytes()),
                "{name}"
            );
        }
    }
}

#[test]
fn a_wrapped_program_is_an_image() {
    const BASE: u64 = 0xffff_f800_0000_0000;
    let code = WrappedSection {
        name: ".text",
        address: 0x1000,
        len: 0x1800,
        protection: Protection {
            read: true,
            execute: true,
            write: false,
        },
    };
    let data = WrappedSection {
        name: ".data",
        address: 0x3000,
        len: 0x1000,
        protection: Protection {
            read: true,
            write: true,
            execute: false,
        },
    };
    let exports = [("Zulu", 0x1010), ("Alpha", 0x3008), ("Mike", 0x1020)];
    let wrapper = WrapperBuilder::new("own-kernel", [1, 2, 3, 4], BASE, 0x1004)
        .sections([code, data])
        .exports(exports.map(|(name, at)| (name.to_owned(), at)))
        .build();
    let mut bytes = wrapper.headers;
    assert_eq!(bytes.len(), WrapperBuilder::HEADERS_LEN as usize);
    bytes.resize(0x4000, 0);
    bytes.extend(&wrapper.tables);
    let image = FlatImage::from_bytes(bytes).unwrap();
    let headers = image.headers();
    assert_eq!(headers.image_size as usize, image.bytes().len());
    assert_eq!(
        (headers.preferred_base, headers.entry_point),
        (BASE, 0x1004)
    );
    assert_eq!(headers.subsystem, Subsystem::Native);
    let sections: Vec<_> = headers.sections.iter().collect();
    assert_eq!(sections.len(), 3);
    assert_eq!(sections[0].protection, code.protection);
    assert_eq!(sections[1].protection, data.protection);
    assert!(!sections[2].protection.write && !sections[2].protection.execute);
    for (name, at) in exports {
        assert_eq!(image.exports().unwrap().find(name).unwrap(), Some(at));
    }
    assert_eq!(image.exports().unwrap().find("November").unwrap(), None);
    let resources = Resources::of(image.bytes(), headers).unwrap();
    assert!(resources.find(16, Some(1)).is_some());
}
