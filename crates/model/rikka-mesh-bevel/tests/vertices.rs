use rikka_mesh_bevel::{Affect, BevelOptions, WidthType};

use crate::support::expect_operator;

fn vertex(width: f32, segments: u32) -> BevelOptions {
    BevelOptions {
        affect: Affect::Vertices,
        width,
        segments,
        ..BevelOptions::default()
    }
}

#[test]
fn vertex_bevels_match_blender() {
    let cases: [(&str, BevelOptions); 7] = [
        ("CUBE_VERTEX_ONE", vertex(0.4, 1)),
        (
            "CUBE_VERTEX_PERCENT",
            BevelOptions {
                width_type: WidthType::Percent,
                ..vertex(30.0, 2)
            },
        ),
        ("CUBE_VERTEX_ALL", vertex(0.3, 2)),
        (
            "CUBE_VERTEX_CLAMP",
            BevelOptions {
                clamp_overlap: true,
                ..vertex(1.5, 2)
            },
        ),
        ("BOWTIE_VERTEX", vertex(0.3, 2)),
        ("FIN_VERTEX", vertex(0.3, 1)),
        ("WIRE_VERTEX", vertex(0.3, 3)),
    ];
    for (case, options) in &cases {
        expect_operator(case, options);
    }
}
