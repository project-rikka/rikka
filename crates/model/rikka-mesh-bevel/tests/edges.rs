use rikka_mesh_bevel::{BevelOptions, WidthType};

use crate::support::{expect_operator, expect_summary};

fn options(width: f32, segments: u32) -> BevelOptions {
    BevelOptions {
        width,
        segments,
        ..BevelOptions::default()
    }
}

#[test]
fn edge_bevels_match_blender() {
    let cases: [(&str, BevelOptions); 13] = [
        ("CUBE_EDGE", options(0.2, 1)),
        ("CUBE_EDGE_THREE", options(0.3, 3)),
        ("CUBE_LOOP_TWO", options(0.25, 2)),
        ("CUBE_ALL_3", options(0.2, 3)),
        ("PIPE", options(0.2, 4)),
        ("GRID_BOUNDARY", options(0.2, 3)),
        ("SPLIT_EDGE", options(0.2, 2)),
        ("LOOP_SLIDE_ON", options(0.2, 2)),
        (
            "LOOP_SLIDE_OFF",
            BevelOptions {
                loop_slide: false,
                ..options(0.2, 2)
            },
        ),
        ("SPHERE_ALL_3", options(0.08, 3)),
        (
            "CONE_ALL_3",
            BevelOptions {
                profile_shape: 0.7,
                ..options(0.1, 3)
            },
        ),
        (
            "CUBE_ALL_CLAMP",
            BevelOptions {
                clamp_overlap: true,
                ..options(1.5, 2)
            },
        ),
        (
            "WEDGE_DEPTH",
            BevelOptions {
                width_type: WidthType::Depth,
                ..options(0.2, 2)
            },
        ),
    ];
    for (case, options) in &cases {
        expect_operator(case, options);
    }
}

#[test]
fn width_types_match_blender() {
    let cases: [(&str, WidthType, f32); 3] = [
        ("CUBE_LOOP_PERCENT", WidthType::Percent, 25.0),
        ("CUBE_LOOP_ABSOLUTE", WidthType::Absolute, 0.3),
        ("WEDGE_WIDTH", WidthType::Width, 0.2),
    ];
    for (case, width_type, width) in cases {
        expect_operator(
            case,
            &BevelOptions {
                width_type,
                ..options(width, 2)
            },
        );
    }
}

#[test]
fn complex_mesh_matches_blender_summary() {
    expect_summary("MONKEY_TOP", &options(0.02, 2));
    expect_summary(
        "MONKEY_ALL_CLAMP",
        &BevelOptions {
            clamp_overlap: true,
            ..options(0.05, 3)
        },
    );
}

#[test]
fn zero_width_leaves_mesh_unchanged() {
    let mut mesh = crate::support::build_case("CUBE_EDGE");
    let before = mesh.to_polymesh();
    let output = rikka_mesh_bevel::bevel_selected(&mut mesh, &options(0.0, 3)).expect("bevel");
    assert!(output.is_empty());
    assert_eq!(mesh.to_polymesh().positions, before.positions);
    assert_eq!(mesh.face_count(), 6);
}
