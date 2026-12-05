use windows_pe::{Error, FileVersion, Pe, RT_ICON, RT_RCDATA, RT_VERSION, ResourceName};

use crate::support::{Builder, Key, Resource, VersionTable, fixture, version_resource};

type Damage = Box<dyn Fn(&[u8]) -> Vec<u8>>;

const ENGLISH_US: u16 = 0x0409;
const GERMAN: u16 = 0x0407;

#[test]
fn compiled_version_info_is_read() {
    let image = fixture("app.exe");
    let pe = Pe::parse(&image).unwrap();
    let info = pe
        .resources()
        .unwrap()
        .version_info()
        .unwrap()
        .expect("version info");
    assert_eq!(info.product_name(), Some("Fixture Product"));
    assert_eq!(info.file_description(), Some("Rikka Fixture App"));
    assert_eq!(info.company_name(), Some("Rikka Test Co"));
    assert_eq!(info.product_version_text(), Some("1.2"));
    assert_eq!(info.file_version_text(), Some("1.2.3.4"));
    assert_eq!(info.original_filename(), Some("fixture.exe"));
    assert_eq!(info.table().map(|table| table.language), Some(ENGLISH_US));
    assert_eq!(info.table().map(|table| table.code_page), Some(0x04b0));
    let file = FileVersion {
        major: 1,
        minor: 2,
        build: 3,
        revision: 4,
    };
    assert_eq!(info.file_version, Some(file));
    assert_eq!(
        info.file_version.map(|version| version.to_string()),
        Some("1.2.3.4".to_owned())
    );
    assert_eq!(
        info.product_version,
        Some(FileVersion {
            major: 1,
            minor: 2,
            build: 0,
            revision: 0
        })
    );
}

#[test]
fn image_without_resources_has_none() {
    let image = fixture("console.exe");
    let resources = Pe::parse(&image).unwrap().resources().unwrap();
    assert!(resources.items().is_empty());
    assert_eq!(resources.version_info(), Ok(None));
    assert!(resources.icon_groups().is_empty());
}

fn two_tables() -> Vec<VersionTable> {
    vec![
        VersionTable {
            language: GERMAN,
            code_page: 1200,
            strings: vec![
                ("ProductName", "Produkt"),
                ("FileDescription", "Beschreibung"),
            ],
        },
        VersionTable {
            language: ENGLISH_US,
            code_page: 1200,
            strings: vec![("ProductName", "Product")],
        },
    ]
}

#[test]
fn version_prefers_english_table_then_first() {
    let cases = [
        ("both", two_tables(), "Product", None),
        (
            "only german",
            two_tables().into_iter().take(1).collect(),
            "Produkt",
            Some("Beschreibung"),
        ),
    ];
    for (name, tables, product, description) in cases {
        let mut builder = Builder::new();
        builder.resources.push(Resource::new(
            16,
            1,
            ENGLISH_US,
            version_resource([2, 0, 0, 1], &tables),
        ));
        let image = builder.build();
        let info = Pe::parse(&image)
            .unwrap()
            .resources()
            .unwrap()
            .version_info()
            .unwrap()
            .unwrap();
        assert_eq!(info.product_name(), Some(product), "{name}");
        assert_eq!(info.file_description(), description, "{name}");
    }
}

#[test]
fn version_resource_in_english_wins_over_earlier_language() {
    let german = vec![VersionTable {
        language: GERMAN,
        code_page: 1200,
        strings: vec![("ProductName", "Produkt")],
    }];
    let english = vec![VersionTable {
        language: ENGLISH_US,
        code_page: 1200,
        strings: vec![("ProductName", "Product")],
    }];
    let mut builder = Builder::new();
    builder.resources.push(Resource::new(
        16,
        1,
        GERMAN,
        version_resource([1, 0, 0, 0], &german),
    ));
    builder.resources.push(Resource::new(
        16,
        1,
        ENGLISH_US,
        version_resource([1, 0, 0, 0], &english),
    ));
    let image = builder.build();
    let info = Pe::parse(&image)
        .unwrap()
        .resources()
        .unwrap()
        .version_info()
        .unwrap()
        .unwrap();
    assert_eq!(info.product_name(), Some("Product"));
}

#[test]
fn resources_keep_ids_names_and_languages() {
    let mut builder = Builder::new();
    builder.resources = vec![
        Resource {
            kind: Key::Id(10),
            name: Key::Name("CABINET"),
            language: 0,
            data: b"cab".to_vec(),
        },
        Resource {
            kind: Key::Id(10),
            name: Key::Id(11111),
            language: ENGLISH_US,
            data: b"table".to_vec(),
        },
        Resource {
            kind: Key::Name("CUSTOM"),
            name: Key::Id(7),
            language: GERMAN,
            data: b"custom".to_vec(),
        },
        Resource::new(3, 1, 0, b"icon".to_vec()),
    ];
    let image = builder.build();
    let resources = Pe::parse(&image).unwrap().resources().unwrap();
    assert_eq!(resources.items().len(), 4);
    let cabinet = resources
        .find(RT_RCDATA, &ResourceName::Text("CABINET".to_owned()))
        .expect("cabinet");
    assert_eq!(cabinet.data, b"cab");
    let table = resources
        .find(RT_RCDATA, &ResourceName::Id(11111))
        .expect("table");
    assert_eq!((table.data, table.language), (&b"table"[..], ENGLISH_US));
    let custom = resources
        .items()
        .iter()
        .find(|resource| resource.kind == ResourceName::Text("CUSTOM".to_owned()))
        .expect("custom kind");
    assert_eq!(
        (custom.name.id(), custom.language, custom.data),
        (Some(7), GERMAN, &b"custom"[..])
    );
    assert_eq!(resources.of_kind(RT_ICON).count(), 1);
    assert_eq!(resources.of_kind(RT_VERSION).count(), 0);
}

#[test]
fn damaged_version_blocks_are_refused() {
    let tables = two_tables();
    let valid = version_resource([1, 2, 3, 4], &tables);
    let cases: [(&str, Damage); 5] = [
        ("empty", Box::new(|_| Vec::new())),
        (
            "short length",
            Box::new(|data| {
                let mut data = data.to_vec();
                data[..2].copy_from_slice(&2u16.to_le_bytes());
                data
            }),
        ),
        (
            "wrong key",
            Box::new(|data| {
                let mut data = data.to_vec();
                data[6] = b'X';
                data
            }),
        ),
        ("header only", Box::new(|data| data[..6].to_vec())),
        ("cut key", Box::new(|data| data[..12].to_vec())),
    ];
    for (name, damage) in cases {
        let mut builder = Builder::new();
        builder
            .resources
            .push(Resource::new(16, 1, ENGLISH_US, damage(&valid)));
        let image = builder.build();
        let result = Pe::parse(&image)
            .unwrap()
            .resources()
            .unwrap()
            .version_info();
        assert_eq!(result, Err(Error::VersionInfo), "{name}");
    }
}

#[test]
fn truncated_version_tables_keep_what_was_read() {
    let valid = version_resource([1, 2, 3, 4], &two_tables());
    let mut builder = Builder::new();
    builder.resources.push(Resource::new(
        16,
        1,
        ENGLISH_US,
        valid[..valid.len() - 20].to_vec(),
    ));
    let image = builder.build();
    let info = Pe::parse(&image)
        .unwrap()
        .resources()
        .unwrap()
        .version_info()
        .unwrap()
        .unwrap();
    assert_eq!(info.file_version_text(), None);
    assert_eq!(info.file_version.map(|version| version.major), Some(1));
}
