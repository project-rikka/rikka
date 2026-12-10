use rikka_spirv::{Error, PackedShader, pack, unpack};

#[test]
fn packed_spirv_unpacks_to_the_same_bytes() {
    let spirv: Vec<u8> = (0..64_u32)
        .flat_map(|word| [0x0723_0203, word, word * 3].map(u32::to_le_bytes))
        .flatten()
        .collect();
    let packed = pack(&spirv).expect("packs");
    assert!(packed.len() < spirv.len());
    assert_eq!(unpack(&packed).expect("unpacks"), spirv);

    let leaked: &'static [u8] = Box::leak(packed.into_boxed_slice());
    let shader = PackedShader {
        packed: leaked,
        hash: rikka_spirv::content_hash(&spirv),
        uses_storage_images: false,
        push_bytes: 0,
    };
    assert_eq!(shader.spirv(), spirv);
}

#[test]
fn bytes_that_are_not_packed_are_refused() {
    let refused = unpack(&[0x03, 0x02, 0x23, 0x07, 0, 0, 1, 0]).expect_err("raw SPIR-V");
    assert!(matches!(refused, Error::Unpack(_)), "{refused}");
}
