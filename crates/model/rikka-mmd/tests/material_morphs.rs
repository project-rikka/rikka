use std::sync::Arc;

use rikka_mmd::{
    Pmx, PmxBlend, PmxGroupOffset, PmxMaterialOffset, PmxOffsets, PmxSphereMode, PmxToon,
};
use rikka_model_core::glam::{Vec3, Vec4};
use rikka_model_core::{Instance, Material, MaterialId, OutlineWidth, Shading, TextureTint, Toon};

use crate::textures::read;

const FIRST: usize = 2;
const SECOND: usize = 3;
const GROUP: usize = 1;
const EDGE_WIDTH: f32 = 0.001;

fn offset(blend: PmxBlend) -> PmxMaterialOffset {
    let still = match blend {
        PmxBlend::Multiply => 1.0,
        PmxBlend::Add => 0.0,
    };
    PmxMaterialOffset {
        material: Some(0),
        blend,
        diffuse: Vec4::splat(still),
        specular: Vec3::splat(still),
        specular_power: still,
        ambient: Vec3::splat(still),
        edge_color: Vec4::splat(still),
        edge_size: still,
        texture_tint: Vec4::splat(still),
        sphere_tint: Vec4::splat(still),
        toon_tint: Vec4::splat(still),
    }
}

fn morphed(edit: impl FnOnce(&mut Pmx), weights: &[(usize, f32)]) -> Material {
    let model = Arc::new(read(edit, &["tex/skin.png"]));
    let root = model.extensions.get::<Pmx>().expect("the document").root;
    let mut instance = Instance::new(Arc::clone(&model));
    let posed = instance
        .pose_mut()
        .weights_mut(root)
        .expect("the root carries the morphs");
    for &(morph, weight) in weights {
        posed[morph] = weight;
    }
    instance.refresh();
    instance.material(MaterialId(0)).clone()
}

fn toon(material: &Material) -> Toon {
    match material.shading {
        Shading::Toon(toon) => toon,
        Shading::Pbr(_) | Shading::Unlit(_) => panic!("PMX materials are toon"),
    }
}

fn close(found: Vec3, expected: Vec3) -> bool {
    found.abs_diff_eq(expected, 1e-5)
}

#[test]
fn material_morphs_scale_everything_before_they_add() {
    let material = morphed(
        |pmx| {
            pmx.materials[0].flags.0 &= !1;
            pmx.materials[0].flags.0 |= 4;
            pmx.morphs[FIRST].offsets = PmxOffsets::Material(vec![PmxMaterialOffset {
                diffuse: Vec4::new(0.0, 0.0, 0.0, -0.5),
                specular: Vec3::splat(0.5),
                specular_power: 4.0,
                edge_color: Vec4::new(1.0, 0.0, 0.0, -1.0),
                edge_size: 2.0,
                ..offset(PmxBlend::Add)
            }]);
            pmx.morphs[SECOND].offsets = PmxOffsets::Material(vec![PmxMaterialOffset {
                material: None,
                diffuse: Vec4::ZERO,
                specular: Vec3::ZERO,
                specular_power: 0.0,
                edge_color: Vec4::ZERO,
                edge_size: 0.0,
                ..offset(PmxBlend::Multiply)
            }]);
        },
        &[(FIRST, 0.5), (SECOND, 0.5)],
    );
    let toon = toon(&material);
    assert_eq!(material.base_color.w, 0.25);
    assert!(material.double_sided, "translucent backs are drawn");
    assert!(!material.casts_shadow, "no shadow without an edge");
    assert_eq!(toon.specular, Vec3::splat(0.3125));
    assert_eq!(toon.specular_power, 4.5);
    assert_eq!(toon.outline.opacity, 0.0);
    assert!(close(toon.outline.color, Vec3::new(0.214_041, 0.0, 0.0)));
    assert_eq!(toon.outline.width, OutlineWidth::Screen(1.5 * EDGE_WIDTH));
}

#[test]
fn groups_and_their_members_scale_materials_one_after_the_other() {
    let material = morphed(
        |pmx| {
            pmx.morphs[GROUP].offsets = PmxOffsets::Group(vec![PmxGroupOffset {
                morph: FIRST,
                ratio: 1.0,
            }]);
            pmx.morphs[FIRST].offsets = PmxOffsets::Material(vec![PmxMaterialOffset {
                diffuse: Vec4::new(1.0, 1.0, 1.0, 0.0),
                ..offset(PmxBlend::Multiply)
            }]);
        },
        &[(GROUP, 0.5), (FIRST, 0.5)],
    );
    assert_eq!(material.base_color.w, 0.25);
}

#[test]
fn texture_tints_fade_the_textures_a_material_has_by_their_alpha() {
    let half = Vec4::new(0.5, 0.5, 0.5, 0.5);
    let kept = TextureTint::default();
    let faded = |towards: f32| TextureTint {
        multiply: Vec3::splat(0.25),
        add: Vec3::splat(towards * 0.5),
    };
    let halved = TextureTint {
        multiply: Vec3::splat(0.5),
        add: Vec3::ZERO,
    };
    let picture = Some(0);
    let cases = [
        (picture, PmxSphereMode::None, [faded(1.0), kept, kept]),
        (picture, PmxSphereMode::Add, [faded(1.0), kept, faded(0.0)]),
        (
            picture,
            PmxSphereMode::Multiply,
            [faded(1.0), kept, faded(1.0)],
        ),
        (
            picture,
            PmxSphereMode::SubTexture,
            [faded(1.0), faded(1.0), kept],
        ),
        (None, PmxSphereMode::Add, [kept, kept, faded(0.0)]),
        (None, PmxSphereMode::None, [kept, kept, kept]),
    ];
    for (texture, mode, [base_color, detail, matcap]) in cases {
        let material = morphed(
            |pmx| {
                pmx.materials[0].texture = texture;
                pmx.materials[0].sphere = (mode != PmxSphereMode::None).then_some(0);
                pmx.materials[0].sphere_mode = mode;
                pmx.materials[0].toon = PmxToon::Shared(0);
                pmx.morphs[FIRST].offsets = PmxOffsets::Material(vec![PmxMaterialOffset {
                    texture_tint: half,
                    sphere_tint: half,
                    toon_tint: half,
                    ..offset(PmxBlend::Multiply)
                }]);
            },
            &[(FIRST, 1.0)],
        );
        let tints = toon(&material).tints;
        let case = format!("{texture:?} with {mode:?}");
        assert_eq!(tints.base_color, base_color, "{case}");
        assert_eq!(tints.detail, detail, "{case}");
        assert_eq!(tints.matcap, matcap, "{case}");
        assert_eq!(tints.shading_ramp, halved, "{case}");
    }
}

#[test]
fn colours_leave_the_file_as_linear_light() {
    let material = morphed(
        |pmx| {
            pmx.materials[0].diffuse = Vec4::new(0.0, 0.0, 0.0, 1.0);
            pmx.materials[0].ambient = Vec3::new(0.5, 1.0, 0.0);
        },
        &[],
    );
    let lit = Vec3::new(0.214_041, 1.0, 0.0);
    assert!(close(material.base_color.truncate(), lit));
    assert!(close(toon(&material).ambient, lit));
}
