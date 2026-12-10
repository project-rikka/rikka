use animator_mmd_layout::{BoneWork, ViewWork, Viewpoint};

use animator_body::Panel;
use animator_cast::{BoneTool, Subject};

use crate::animator::{Animator, Column, Kind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MmdAction {
    Numeric,
    ZeroAngles,
    DropUnused,
    Pick(Kind),
    Correct,
    MorphScale,
    CenterBias,
    PasteElsewhere,
    OpenColumn(Column),
    CloseColumn(Column),
    DropPanel(Panel),
    ShiftLips,
    Blinks,
    ResetMorphs,
    RegisterMorphs,
    PhysicsBones,
    PhysicsKeys,
    SetPhysicsKeys(bool),
    GroundShadow,
    GroundShadowColor,
    Grid,
    Tool(BoneTool),
    AllBones,
    UnregisteredBones,
    NextBone(bool),
    View(Viewpoint),
    AutoCurve,
    LoadPose,
    SavePose,
}

impl MmdAction {
    pub(crate) fn run(self, animator: &mut Animator) {
        match self {
            Self::Numeric => animator.open_numeric(),
            Self::ZeroAngles => animator.zero_angles(),
            Self::DropUnused => animator.drop_unused_keys(),
            Self::Pick(kind) => animator.pick_kind(kind),
            Self::Correct => animator.open_correction(),
            Self::MorphScale => animator.open_morph_scale(),
            Self::CenterBias => animator.open_center_bias(),
            Self::PasteElsewhere => animator.paste_elsewhere(),
            Self::OpenColumn(column) => animator.open_column(column),
            Self::CloseColumn(column) => animator.close_column(column),
            Self::DropPanel(panel) => animator.drop_panel_keys(panel),
            Self::ShiftLips => animator.open_lip_shift(),
            Self::Blinks => animator.open_blinks(),
            Self::ResetMorphs => animator.reset_all_morphs(),
            Self::RegisterMorphs => animator.register_all_morphs(),
            Self::PhysicsBones => animator.pick_physics_bones(),
            Self::PhysicsKeys => animator.pick_physics_keys(true),
            Self::SetPhysicsKeys(on) => animator.set_physics_keys(on),
            Self::GroundShadow => animator.toggle_ground_shadow(),
            Self::GroundShadowColor => animator.open_ground_shadow(),
            Self::Grid => animator.toggle_grid(),
            Self::Tool(tool) => animator.set_bone_tool(tool),
            Self::AllBones => animator.pick_all_bones(),
            Self::UnregisteredBones => animator.pick_unregistered_bones(),
            Self::NextBone(forward) => animator.choose_next_bone(forward),
            Self::View(viewpoint) => animator.view_from(viewpoint),
            Self::AutoCurve => animator.toggle_auto_curve(),
            Self::LoadPose => animator.choose_pose(),
            Self::SavePose => animator.save_pose(),
        }
    }

    pub(crate) fn enabled(self, animator: &Animator) -> bool {
        let figure = matches!(animator.subject(), Some(Subject::Figure(_)));
        let still = !animator.transport().is_playing();
        match self {
            Self::Numeric | Self::ZeroAngles | Self::Correct => {
                still
                    && match animator.subject() {
                        Some(Subject::Camera) => true,
                        Some(Subject::Figure(_)) => animator.chosen_bone().is_some(),
                        _ => false,
                    }
            }
            Self::MorphScale | Self::PasteElsewhere => animator.has_picks(),
            Self::CenterBias
            | Self::DropPanel(_)
            | Self::ShiftLips
            | Self::Blinks
            | Self::ResetMorphs
            | Self::RegisterMorphs
            | Self::PhysicsBones
            | Self::PhysicsKeys
            | Self::AllBones
            | Self::UnregisteredBones => figure,
            Self::SetPhysicsKeys(_) => figure && animator.has_picks(),
            Self::LoadPose | Self::SavePose => animator.can_pose(),
            Self::DropUnused | Self::OpenColumn(_) | Self::CloseColumn(_) => {
                animator.subject().is_some()
            }
            Self::Pick(Kind::Bones | Kind::Morphs | Kind::Switches) => figure,
            Self::Pick(Kind::Camera) => animator.has_camera(),
            Self::Pick(Kind::Light | Kind::Accessory)
            | Self::GroundShadow
            | Self::GroundShadowColor
            | Self::Grid
            | Self::Tool(_)
            | Self::NextBone(_)
            | Self::View(_)
            | Self::AutoCurve => true,
        }
    }
}
