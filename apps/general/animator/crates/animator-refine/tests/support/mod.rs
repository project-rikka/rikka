use std::sync::{Arc, LazyLock};

use animator_body::{Body, HumanBone, HumanPose, Side};
use animator_refine::{Measures, Performance, Recipe, Request, refine};
use rikka_humanoid::Anatomy;
use rikka_mmd::{FRAMES_PER_SECOND, PmxImporter, Puppet, Vmd};
use rikka_model_core::glam::Vec3;
use rikka_model_core::{Import, ImportOptions, Instance, Model, Registry};

const MIKU: &[u8] =
    include_bytes!("../../../../../../../crates/model/rikka-mmd/assets/mmd/miku.pmx");
const DANCE: &[u8] =
    include_bytes!("../../../../../../../crates/model/rikka-mmd/assets/mmd/motion.vmd");

static MODEL: LazyLock<Arc<Model>> = LazyLock::new(|| {
    Arc::new(
        Import::named_bytes(
            "miku.pmx",
            MIKU.to_vec(),
            Arc::new(Registry::new().with_importer(PmxImporter)),
        )
        .run()
        .expect("the sample model reads"),
    )
});

pub(crate) static BODY: LazyLock<Body> = LazyLock::new(|| {
    Body::from_anatomy(&MODEL, &Anatomy::recognize(&MODEL)).expect("miku is human")
});

pub(crate) static DANCED: LazyLock<Vec<HumanPose>> = LazyLock::new(|| {
    let vmd = Vmd::read(DANCE, &ImportOptions::default()).expect("the sample motion reads");
    let (animation, switches) = (vmd.animation(&MODEL), vmd.switches(&MODEL));
    let mut instance = Instance::new(Arc::clone(&MODEL));
    (0..=vmd.last_frame())
        .map(|frame| {
            let time = frame as f32 / FRAMES_PER_SECOND;
            instance.pose_mut().reset(&MODEL);
            animation.apply(time, instance.pose_mut());
            if let Some(puppet) = instance.rig_as_mut::<Puppet>() {
                switches.apply(time, puppet);
            }
            instance.refresh();
            BODY.read(&instance)
        })
        .collect()
});

pub(crate) fn rest() -> HumanPose {
    *BODY.rest_pose()
}

pub(crate) struct Tried {
    pub(crate) poses: Vec<HumanPose>,
    pub(crate) before: Measures,
    pub(crate) after: Measures,
}

pub(crate) fn refined(poses: &[HumanPose], recipe: &Recipe) -> Tried {
    held(poses, &vec![[0.0; 2]; poses.len()], recipe)
}

pub(crate) fn held(poses: &[HumanPose], pinned: &[[f32; 2]], recipe: &Recipe) -> Tried {
    let performance = Performance {
        body: &BODY,
        physique: None,
        poses,
        pinned,
    };
    let request = Request {
        recipe,
        measured: true,
        proceed: &|_| true,
    };
    let refined = refine(performance, request).expect("nothing stops the work");
    let comparison = refined.comparison.expect("the measures were asked for");
    Tried {
        poses: refined.poses,
        before: comparison.before,
        after: comparison.after,
    }
}

pub(crate) fn places(poses: &[HumanPose], bone: HumanBone) -> Vec<Vec3> {
    poses
        .iter()
        .map(|pose| BODY.fk(pose).position(bone) / BODY.scale())
        .collect()
}

pub(crate) fn lowest_sole(pose: &HumanPose) -> f32 {
    let worlds = BODY.fk(pose);
    Side::BOTH
        .map(|side| BODY.sole_height(&worlds, side) / BODY.scale())
        .into_iter()
        .fold(f32::MAX, f32::min)
}

pub(crate) fn sharpest_turn(poses: &[HumanPose]) -> f32 {
    HumanBone::ALL
        .iter()
        .filter(|bone| BODY.has(**bone))
        .flat_map(|bone| {
            poses.windows(2).map(|pair| {
                BODY.local_rotation(*bone, &pair[0])
                    .angle_between(BODY.local_rotation(*bone, &pair[1]))
            })
        })
        .fold(0.0, f32::max)
}
