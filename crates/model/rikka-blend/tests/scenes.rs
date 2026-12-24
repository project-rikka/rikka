use rikka_image::{ColorType, Image, WebP};
use rikka_model_core::{Alpha, Import};

use crate::support::{assert_shapes, asset, read, registry};

#[test]
fn modifiers_match_blender() {
    let model = read("scene.blend");

    assert_eq!(model.metadata.importer, "Blender");
    assert_eq!(model.metadata.generator.as_deref(), Some("Blender 5.2"));
    assert_shapes(
        &model,
        None,
        &[
            (
                "creased",
                192,
                12.813_54,
                [-1.0, -1.0, -1.0],
                [0.8395, 0.9118, 0.9118],
            ),
            (
                "mirrored",
                1936,
                24.921_75,
                [2.6328, -0.8516, -0.9844],
                [5.3672, 0.8516, 0.9844],
            ),
            ("arrayed", 42, 84.0, [-1.0, 3.0, -1.0], [7.0, 5.0, 1.0]),
            (
                "solid",
                2019,
                33.933_82,
                [-2.5227, 3.1484, -7.0173],
                [10.5227, 11.3454, 0.9844],
            ),
            ("welded", 12, 24.0, [7.0, -1.0, -1.0], [9.0, 1.0, 1.0]),
            ("body", 44, 35.538_8, [-1.25, -7.0, 0.0], [1.25, -5.0, 4.0]),
        ],
    );
}

#[test]
fn skinning_and_shape_keys_match_blender() {
    let model = read("scene.blend");

    let animation = &model.animations[0];
    assert!((animation.duration() - 20.0 / 24.0).abs() < 1.0e-5);
    assert_shapes(
        &model,
        Some(15.0 / 24.0),
        &[(
            "body",
            44,
            37.255_49,
            [-1.4609, -8.0179, -0.0022],
            [1.4609, -4.9876, 4.1839],
        )],
    );
}

#[test]
fn only_faces_over_clear_texels_make_a_material_see_through() {
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
    const PACKED: usize = 74;
    const COLUMNS: usize = 5;
    const ROWS: usize = 10;
    let studio = std::fs::read(asset("studio.blend")).unwrap();
    let studio = zstd::decode_all(&studio[..]).unwrap();
    let clear_at = |column: usize, row: usize| {
        let clear = row * COLUMNS + column;
        let texels = (0..ROWS * COLUMNS)
            .flat_map(|at| [0, 0, 0, if at == clear { 0 } else { u8::MAX }])
            .collect();
        Image::from_rgba8(COLUMNS as u32, ROWS as u32, texels).unwrap()
    };
    let cases = [
        (
            "no alpha",
            Image::new(1, 1, ColorType::Rgb8).unwrap(),
            Alpha::Opaque,
        ),
        (
            "clear outside the faces",
            clear_at(COLUMNS - 1, 1),
            Alpha::Opaque,
        ),
        ("clear under the faces", clear_at(0, ROWS - 2), Alpha::Blend),
    ];
    for (case, image, expected) in cases {
        let mut packed = image.write(WebP).lossless().to_bytes().unwrap();
        assert!(packed.len() <= PACKED, "{case}: {} bytes", packed.len());
        packed.resize(PACKED, 0);
        let mut bytes = studio.clone();
        while let Some(at) = bytes
            .windows(PACKED)
            .position(|bytes| bytes.starts_with(PNG))
        {
            bytes[at..at + PACKED].copy_from_slice(&packed);
        }
        let model = Import::named_bytes("studio.blend", bytes, registry())
            .run()
            .unwrap();
        let painted = model.materials.iter().find(|held| held.name == "Painted");
        assert_eq!(painted.unwrap().alpha, expected, "{case}");
    }
}
