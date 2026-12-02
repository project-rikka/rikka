use rikka_mesh_edit::{EditMesh, SelectMode};
use rikka_mesh_reduce::{
    Axis, Collapse, DecimateOptions, Delimit, decimate, decimate_collapse, decimate_planar,
};

use crate::support::{
    Mesh, Outcome, Pick, assert_mesh, assert_outcome, edit_mesh, oracle, select, selected,
};

#[test]
fn decimate_wide_matches_blender() {
    let sphere: Mesh = oracle("decimate", "SPHERE");
    let monkey: Mesh = oracle("decimate", "MONKEY");
    let even: Vec<u32> = (0..114).step_by(2).collect();
    let cases: [(&Mesh, Option<&[u32]>, DecimateOptions, &str); 4] = [
        (
            &sphere,
            None,
            DecimateOptions {
                ratio: 0.4,
                use_vertex_group: true,
                ..DecimateOptions::default()
            },
            "SPHERE_GROUP",
        ),
        (
            &sphere,
            None,
            DecimateOptions {
                ratio: 0.3,
                use_symmetry: true,
                symmetry_axis: Axis::Z,
                ..DecimateOptions::default()
            },
            "SPHERE_SYMMETRY",
        ),
        (
            &sphere,
            Some(&even),
            DecimateOptions {
                ratio: 0.5,
                ..DecimateOptions::default()
            },
            "SPHERE_PART",
        ),
        (
            &monkey,
            None,
            DecimateOptions {
                ratio: 0.5,
                ..DecimateOptions::default()
            },
            "MONKEY_HALF",
        ),
    ];
    for (fixture, verts, options, name) in cases {
        let mut mesh: EditMesh = match verts {
            Some(verts) => {
                let mut mesh = edit_mesh(fixture, SelectMode::VERT);
                select(
                    &mut mesh,
                    Pick {
                        verts,
                        ..Pick::default()
                    },
                );
                mesh
            }
            None => selected(fixture, SelectMode::VERT),
        };
        decimate(&mut mesh, &options).expect("valid options");
        assert_outcome(&mesh, &oracle::<Outcome>("decimate", name));
    }
}

#[test]
fn decimate_modifier_matches_blender() {
    let monkey: Mesh = oracle("decimate", "MONKEY");
    let mut mesh = edit_mesh(&monkey, SelectMode::VERT);
    decimate_collapse(
        &mut mesh,
        &Collapse {
            factor: 0.35,
            symmetry: Some(Axis::X),
            ..Collapse::default()
        },
    );
    assert_mesh(&mesh, &oracle::<Mesh>("decimate", "MODIFIER_MONKEY"));

    let mut mesh = edit_mesh(&monkey, SelectMode::VERT);
    decimate_planar(&mut mesh, 15.0f32.to_radians(), false, Delimit::empty());
    assert_mesh(&mesh, &oracle::<Mesh>("decimate", "MODIFIER_PLANAR"));

    let mut mesh = edit_mesh(&monkey, SelectMode::VERT);
    decimate_planar(&mut mesh, 25.0f32.to_radians(), true, Delimit::UV);
    assert_mesh(
        &mesh,
        &oracle::<Mesh>("decimate", "MODIFIER_PLANAR_BOUNDARY"),
    );
}
