use rikka_mesh_bevel::{BevelOptions, FaceStrength};

use crate::support::expect_operator;

fn options(width: f32, segments: u32) -> BevelOptions {
    BevelOptions {
        width,
        segments,
        ..BevelOptions::default()
    }
}

#[test]
fn attribute_outputs_match_blender() {
    let cases: [(&str, BevelOptions); 6] = [
        (
            "CUBE_HARDEN",
            BevelOptions {
                harden_normals: true,
                ..options(0.2, 3)
            },
        ),
        (
            "CUBE_STRENGTH",
            BevelOptions {
                face_strength: FaceStrength::All,
                ..options(0.2, 2)
            },
        ),
        (
            "CUBE_STRENGTH_AFFECTED",
            BevelOptions {
                face_strength: FaceStrength::Affected,
                ..options(0.2, 2)
            },
        ),
        (
            "CUBE_MATERIAL",
            BevelOptions {
                material: Some(1),
                ..options(0.2, 2)
            },
        ),
        (
            "CUBE_MARKS",
            BevelOptions {
                mark_seam: true,
                mark_sharp: true,
                ..options(0.2, 3)
            },
        ),
        (
            "CYLINDER_HARDEN",
            BevelOptions {
                harden_normals: true,
                ..options(0.15, 2)
            },
        ),
    ];
    for (case, options) in &cases {
        expect_operator(case, options);
    }
}
