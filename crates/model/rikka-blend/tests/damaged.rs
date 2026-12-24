use std::cell::RefCell;

use rikka_model_core::Import;
use rikka_test_property::{Damaged, Property};

use crate::support::{asset, registry};

const ZSTD_FRAME: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];

fn uncompressed(name: &str) -> Vec<u8> {
    let bytes = std::fs::read(asset(name)).unwrap();
    match bytes.starts_with(&ZSTD_FRAME) {
        true => zstd::stream::decode_all(bytes.as_slice()).unwrap(),
        false => bytes,
    }
}

#[test]
fn damaged_files_never_panic() {
    let originals = ["scene.blend", "studio.blend"].map(uncompressed);
    let reads = RefCell::new(0_usize);
    Property::new().cases(192).check(
        |source| {
            let original = &originals[source.below(originals.len())];
            match source.bool() {
                true => source.damage(original),
                false => Damaged(source.mutate(original)),
            }
        },
        |damaged| {
            if Import::named_bytes("damaged.blend", damaged.0, registry())
                .run()
                .is_ok()
            {
                *reads.borrow_mut() += 1;
            }
        },
    );
    assert!(reads.into_inner() > 0, "no damaged file was read at all");
}
