mod range_locks;

use rikka_nt_files::{Descriptors, DescriptorsBuilder, Marks};

#[test]
fn marks_survive_being_kept() {
    for marks in [
        Marks::default(),
        Marks {
            flags: Some(6),
            created: None,
        },
        Marks {
            flags: Some(0),
            created: Some(132_000_000_000_000_000),
        },
    ] {
        assert_eq!(Marks::decode(&marks.encode()), marks);
    }
    assert_eq!(Marks::decode(b"other"), Marks::default());
}

#[test]
fn descriptors_are_found_whatever_the_case() {
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join("descriptors");
    let mut builder = DescriptorsBuilder::new(vec![b"first".to_vec(), b"second".to_vec()]);
    builder.add("Windows\\System32", 1);
    builder.add("Windows", 0);
    builder.save(&path).expect("they are kept");
    let descriptors = Descriptors::load(&path).expect("they are read");
    assert_eq!(
        descriptors.find("\\WINDOWS\\system32"),
        Some(&b"second"[..])
    );
    assert_eq!(descriptors.find("\\Windows\\"), Some(&b"first"[..]));
    assert_eq!(descriptors.find("\\Users"), None);
}
