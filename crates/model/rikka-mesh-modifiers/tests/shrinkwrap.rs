use glam::Vec3;
use rikka_mesh_modifiers::{ObjectRef, Shrinkwrap, WrapMethod, WrapMode};
use rikka_polymesh::Polymesh;

use crate::support::{Probe, Scene, assert_close, cube, grid_with, oracle, placement, run_in};

fn sheet() -> Polymesh {
    let positions = (0..9)
        .map(|index| {
            let (x, y) = ((index % 3) as f32, (index / 3) as f32);
            Vec3::new(x * 1.5 - 1.0, y * 1.5 - 1.0, 1.5 + 0.1 * x)
        })
        .collect();
    grid_with(positions)
}

fn scene() -> Scene {
    Scene {
        matrix: placement([0.1, 0.0, 0.2], [0.0, 0.1, 0.0], [1.0; 3]),
        ..Scene::default()
    }
    .with_object(
        placement([0.2, 0.3, -0.4], [0.3, 0.2, 0.1], [1.2, 0.8, 1.0]),
        Some(cube()),
    )
}

#[test]
fn shrinkwrap_matches_blender() {
    let base = Shrinkwrap {
        target: Some(ObjectRef::new(0)),
        ..Shrinkwrap::default()
    };
    let cases: [(Shrinkwrap, &str); 5] = [
        (base.clone(), "SHRINK_NEAREST"),
        (
            Shrinkwrap {
                wrap_mode: WrapMode::Outside,
                offset: 0.1,
                ..base.clone()
            },
            "SHRINK_OUTSIDE_OFFSET",
        ),
        (
            Shrinkwrap {
                wrap_method: WrapMethod::NearestVertex,
                offset: 0.05,
                ..base.clone()
            },
            "SHRINK_VERTEX",
        ),
        (
            Shrinkwrap {
                wrap_method: WrapMethod::Project,
                use_project: [false, false, true],
                use_negative_direction: true,
                use_positive_direction: false,
                ..base.clone()
            },
            "SHRINK_PROJECT_Z",
        ),
        (
            Shrinkwrap {
                wrap_method: WrapMethod::TargetProject,
                wrap_mode: WrapMode::AboveSurface,
                offset: 0.05,
                ..base
            },
            "SHRINK_TARGET_PROJECT",
        ),
    ];
    let scene = scene();
    for (shrinkwrap, name) in cases {
        let probe: Probe = oracle("scene", name);
        let evaluated = run_in(&sheet(), shrinkwrap, &scene).mesh;
        assert_close(&evaluated.positions, &probe.positions);
    }
}
