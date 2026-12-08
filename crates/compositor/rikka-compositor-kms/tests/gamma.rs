use rikka_compositor_kms::{COLOR_LUT_ENTRY_SIZE, GammaRamp};

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_ne_bytes([bytes[at], bytes[at + 1]])
}

#[test]
fn gamma_ramp_follows_the_drm_color_lut_layout() {
    let ramp = GammaRamp::from_fn(3, |level| [level, level / 2.0, 1.0 - level]);
    let blob = ramp.blob();
    assert_eq!(blob.len(), 3 * COLOR_LUT_ENTRY_SIZE);
    let expected = [
        [0, 0, 65_535],
        [32_768, 16_384, 32_768],
        [65_535, 32_768, 0],
    ];
    for (index, [red, green, blue]) in expected.into_iter().enumerate() {
        let at = index * COLOR_LUT_ENTRY_SIZE;
        assert_eq!(u16_at(&blob, at), red, "red of entry {index}");
        assert_eq!(u16_at(&blob, at + 2), green, "green of entry {index}");
        assert_eq!(u16_at(&blob, at + 4), blue, "blue of entry {index}");
        assert_eq!(u16_at(&blob, at + 6), 0, "reserved of entry {index}");
    }
}

#[test]
fn gamma_ramp_clamps_and_spans_the_whole_range() {
    let ramp = GammaRamp::from_fn(256, |level| [level * 2.0, level - 1.0, level]);
    assert_eq!(ramp.len(), 256);
    assert_eq!(ramp.entries()[255], [65_535, 0, 65_535]);
    assert_eq!(GammaRamp::identity(2).entries(), &[[0; 3], [65_535; 3]]);
}
