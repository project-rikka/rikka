use animator_motion_export::{
    Error, MotionFormat, Options, Piece, PropSource, Reason, bake, export,
};
use animator_prop::{PropKey, PropKind, PropMotion, PropSetting};
use rikka_model::glam::Mat4;
use rikka_model::humanoid::Anatomy;
use rikka_model::mmd::{Pmx, Vmd, VmdCurve};
use rikka_model::vrm::VrmAnimation;
use rikka_model::{HumanBone, ImportOptions, Model};

use crate::support::{assert_near, hat_model, miku, playing, prop, world_of, written};

const ROOT_BONE: &str = "全ての親";
const FOLLOWED: [&str; 2] = ["センター", "頭"];
const FRAMES: [u32; 3] = [0, 15, 30];

fn travelling() -> PropMotion {
    let mut motion = PropMotion::default();
    motion.levels.yaw = 45.0;
    for (frame, value) in [(0, 0.0), (30, 1.0)] {
        motion.tracks_mut().insert(PropKey {
            setting: PropSetting::X,
            frame,
            value,
            curve: VmdCurve::LINEAR,
        });
    }
    motion
}

fn placement(prop: &PropSource, frame: u32) -> Mat4 {
    prop.motion.levels_at(frame as f32).transform()
}

fn alone(prop: &PropSource) -> Piece {
    Piece::Prop {
        prop: Box::new(prop.clone()),
        figures: Vec::new(),
        items: Vec::new(),
    }
}

#[test]
fn pmx_prop_vmd_carries_its_placement_on_the_root_bone() {
    let set = prop("Set", PropKind::Stage, miku(), travelling());
    let folder = tempfile::tempdir().unwrap();
    let written = export(
        &alone(&set),
        MotionFormat::Vmd,
        Options::default(),
        &folder.path().join("set"),
    )
    .expect("the prop exports");
    assert!(written.warnings.is_empty(), "{:?}", written.warnings);
    let motion = Vmd::read(
        &std::fs::read(&written.path).unwrap(),
        &ImportOptions::default(),
    )
    .expect("the VMD reads");
    assert!(motion.bones.iter().any(|key| key.bone == ROOT_BONE));

    let mut model = miku();
    let rest = model.world_transforms();
    model.animations = vec![motion.animation(&model)];
    for frame in FRAMES {
        let instance = playing(model.clone(), frame);
        for name in FOLLOWED {
            let node = model.find_node(name).expect("a standard bone");
            let expected = placement(&set, frame) * rest[node.index()];
            assert_near(
                expected.w_axis.truncate(),
                world_of(&instance, name).w_axis.truncate(),
                &format!("{name} at frame {frame}"),
            );
        }
    }
}

#[test]
fn pmx_prop_without_a_root_bone_warns_that_its_placement_is_left_out() {
    let mut model = miku();
    let pmx = model.extensions.get_mut::<Pmx>().expect("a PMX model");
    for bone in &mut pmx.bones {
        if bone.name == ROOT_BONE {
            bone.name = "親".to_owned();
        }
    }
    let set = prop("Set", PropKind::Stage, model, travelling());
    let baked = bake(&alone(&set), MotionFormat::Vmd, Options::default()).expect("it bakes");
    assert!(
        baked
            .warnings
            .iter()
            .any(|warning| warning.to_string().contains(ROOT_BONE)),
        "{:?}",
        baked.warnings
    );
}

fn hips(model: &Model) -> usize {
    Anatomy::recognize(model)
        .node(HumanBone::Hips)
        .expect("a humanoid model")
        .index()
}

#[test]
fn humanoid_prop_round_trips_through_vrma() {
    let dancer = prop("Dancer", PropKind::Stage, miku(), travelling());
    let source = miku();
    let rest_hips = source.world_transforms()[hips(&source)].w_axis.truncate();
    let folder = tempfile::tempdir().unwrap();
    let reread = written(&alone(&dancer), MotionFormat::Vrma, folder.path(), "dancer");
    let held = reread
        .extensions
        .get::<VrmAnimation>()
        .and_then(|animation| animation.humanoid.bone(HumanBone::Hips))
        .expect("the animation names its hips");
    for frame in FRAMES {
        let instance = playing(reread.clone(), frame);
        let expected = placement(&dancer, frame).transform_point3(rest_hips);
        let got = instance.worlds()[held.index()].w_axis.truncate();
        assert_near(expected, got, &format!("hips at frame {frame}"));
    }
}

#[test]
fn non_humanoid_prop_is_refused_as_vrma() {
    let hat = prop("Hat", PropKind::Stage, hat_model(), travelling());
    assert!(matches!(
        bake(&alone(&hat), MotionFormat::Vrma, Options::default()),
        Err(Error::Unsupported {
            reason: Reason::NeedsHumanoid,
            ..
        })
    ));
}
