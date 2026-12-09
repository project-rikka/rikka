use animator_motion_export::{MotionFormat, PieceKind, Reason};

use MotionFormat::{Bvh, Fbx, Glb, Gltf, Vmd, Vrma};

const ANIMAL: PieceKind = PieceKind::Figure {
    humanoid: false,
    pmx: false,
};
const PMX_FIGURE: PieceKind = PieceKind::Figure {
    humanoid: false,
    pmx: true,
};
const GLTF_PROP: PieceKind = PieceKind::Prop {
    humanoid: false,
    pmx: false,
};
const PMX_PROP: PieceKind = PieceKind::Prop {
    humanoid: false,
    pmx: true,
};

#[test]
fn each_subject_names_why_a_format_cannot_hold_it() {
    let table: [(PieceKind, [Result<(), Reason>; 6]); 9] = [
        (
            ANIMAL,
            [
                Err(Reason::NeedsMmdModel),
                Ok(()),
                Ok(()),
                Ok(()),
                Err(Reason::NeedsHumanoid),
                Ok(()),
            ],
        ),
        (
            PMX_FIGURE,
            [
                Ok(()),
                Ok(()),
                Ok(()),
                Ok(()),
                Err(Reason::NeedsHumanoid),
                Ok(()),
            ],
        ),
        (
            GLTF_PROP,
            [
                Err(Reason::NeedsMmdModel),
                Ok(()),
                Ok(()),
                Ok(()),
                Err(Reason::NeedsHumanoid),
                Ok(()),
            ],
        ),
        (
            PMX_PROP,
            [
                Ok(()),
                Ok(()),
                Ok(()),
                Ok(()),
                Err(Reason::NeedsHumanoid),
                Ok(()),
            ],
        ),
        (
            PieceKind::Camera,
            [
                Ok(()),
                Ok(()),
                Ok(()),
                Ok(()),
                Err(Reason::SkeletonOnly),
                Err(Reason::SkeletonOnly),
            ],
        ),
        (
            PieceKind::Look,
            [
                Ok(()),
                Ok(()),
                Ok(()),
                Ok(()),
                Err(Reason::SkeletonOnly),
                Err(Reason::SkeletonOnly),
            ],
        ),
        (
            PieceKind::Emitter,
            [
                Err(Reason::NotInVmd),
                Ok(()),
                Ok(()),
                Ok(()),
                Err(Reason::SkeletonOnly),
                Err(Reason::SkeletonOnly),
            ],
        ),
        (PieceKind::Sound, [Err(Reason::SoundOnlyRikka); 6]),
        (
            PieceKind::Scene,
            [
                Err(Reason::NotInVmd),
                Ok(()),
                Ok(()),
                Ok(()),
                Err(Reason::SkeletonOnly),
                Err(Reason::SkeletonOnly),
            ],
        ),
    ];
    for (kind, expected) in table {
        for (format, held) in [Vmd, Glb, Gltf, Fbx, Vrma, Bvh].into_iter().zip(expected) {
            assert_eq!(format.holds(kind), held, "{} of {kind:?}", format.name());
        }
    }
    assert_eq!(Vmd.holds(PieceKind::Wind), Err(Reason::NotInVmd));
}
