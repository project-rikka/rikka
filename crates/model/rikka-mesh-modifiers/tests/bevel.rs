use rikka_mesh_modifiers::{
    Bevel, BevelAffect, BevelFaceStrength, BevelLimitMethod, BevelOffsetType,
};

use crate::compare::{MeshData, assert_corner_normals, assert_face_values, assert_mesh};
use crate::support::{oracle, run};

const FILE: &str = "bevel";
const FACE_STRENGTH: &str = "__mod_weightednormals_faceweight";

#[test]
fn bevel_matches_blender() {
    let cases: [(&str, &[&str], Bevel, &str); 3] = [
        ("CUBE_INPUT", &[], Bevel::default(), "BEVEL_CUBE"),
        (
            "CUBE_GROUP_INPUT",
            &["Corner"],
            Bevel {
                affect: BevelAffect::Vertices,
                limit_method: BevelLimitMethod::VertexGroup,
                vertex_group: String::from("Corner"),
                segments: 2,
                offset_type: BevelOffsetType::Width,
                width: 0.4,
                ..Bevel::default()
            },
            "BEVEL_VERTICES",
        ),
        (
            "PRISM_INPUT",
            &[],
            Bevel {
                angle_limit: 60.0f32.to_radians(),
                width: 0.3,
                use_clamp_overlap: false,
                loop_slide: false,
                offset_type: BevelOffsetType::Depth,
                ..Bevel::default()
            },
            "BEVEL_ANGLE",
        ),
    ];
    for (input, groups, bevel, expected) in cases {
        let input: MeshData = oracle(FILE, input);
        let evaluated = run(&input.build(groups), bevel);
        assert_mesh(&evaluated.mesh, &oracle(FILE, expected));
    }
}

#[test]
fn bevel_harden_normals_match_blender() {
    let bevel = Bevel {
        segments: 2,
        harden_normals: true,
        face_strength_mode: BevelFaceStrength::Affected,
        width: 0.25,
        ..Bevel::default()
    };
    let input: MeshData = oracle(FILE, "CUBE_INPUT");
    let evaluated = run(&input.build(&[]), bevel);
    let expected: MeshData = oracle(FILE, "BEVEL_HARDEN");
    assert_mesh(&evaluated.mesh, &expected);
    let normals: Vec<[f32; 3]> = oracle(FILE, "BEVEL_HARDEN_NORMALS");
    assert_corner_normals(&evaluated.mesh, &expected, &normals);
    let strengths: Vec<i32> = oracle(FILE, "BEVEL_HARDEN_STRENGTH");
    assert_face_values(&evaluated.mesh, FACE_STRENGTH, &expected, &strengths);
}
