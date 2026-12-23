use animator_body::Panel;
use animator_inspector::PropEditing;
use animator_library_browser::Shelving;
use animator_motion::Mode;
use rikka_app::prelude::*;

use super::MmdAction;
use crate::animator::{Animator, Column, Kind, LookPart, Starter};
use crate::command::Command;

pub(crate) fn menus(animator: &Animator) -> MenuBar {
    let entry = |command: Command, label: Label| command.entry(label, animator);
    let act = |action: MmdAction, label: Label| Command::Mmd(action).entry(label, animator);
    menu_bar()
        .menu(
            tr!("animator.mmd.menu.file"),
            [
                entry(Command::NewScene, tr!("animator.mmd.command.new")),
                entry(Command::OpenScene, tr!("animator.mmd.command.open")),
                entry(Command::SaveScene, tr!("animator.mmd.command.save")),
                entry(Command::SaveSceneAs, tr!("animator.mmd.command.save_as")),
                entry(Command::CollectScene, tr!("animator.command.collect_scene")),
                menu_separator(),
                entry(
                    Command::ExportVideo,
                    tr!("animator.mmd.command.export_video"),
                ),
                menu_separator(),
                act(MmdAction::LoadPose, tr!("animator.mmd.command.load_pose")),
                act(MmdAction::SavePose, tr!("animator.mmd.command.save_pose")),
                menu_separator(),
                entry(Command::Add, tr!("animator.mmd.command.load_motion")),
                entry(
                    Command::ExportMotion,
                    tr!("animator.mmd.command.save_motion"),
                ),
                menu_separator(),
                entry(Command::Add, tr!("animator.mmd.command.load_wav")),
                menu_separator(),
                entry(Command::Close, tr!("animator.mmd.command.exit")),
            ],
        )
        .menu(
            tr!("animator.mmd.menu.edit"),
            [
                act(MmdAction::Numeric, tr!("animator.mmd.command.numeric")),
                act(
                    MmdAction::ZeroAngles,
                    tr!("animator.mmd.command.zero_angles"),
                ),
                menu_separator(),
                act(
                    MmdAction::DropUnused,
                    tr!("animator.mmd.command.drop_unused"),
                ),
                menu_separator(),
                act(
                    MmdAction::Pick(Kind::Camera),
                    tr!("animator.mmd.command.pick_camera"),
                ),
                act(
                    MmdAction::Pick(Kind::Light),
                    tr!("animator.mmd.command.pick_light"),
                ),
                act(
                    MmdAction::Pick(Kind::Accessory),
                    tr!("animator.mmd.command.pick_accessory"),
                ),
                menu_separator(),
                act(
                    MmdAction::Pick(Kind::Bones),
                    tr!("animator.mmd.command.pick_bones"),
                ),
                act(
                    MmdAction::Pick(Kind::Morphs),
                    tr!("animator.mmd.command.pick_morphs"),
                ),
                act(
                    MmdAction::Pick(Kind::Switches),
                    tr!("animator.mmd.command.pick_switches"),
                ),
                menu_separator(),
                act(
                    MmdAction::PasteElsewhere,
                    tr!("animator.mmd.command.paste_elsewhere"),
                ),
                menu_separator(),
                act(
                    MmdAction::OpenColumn(Column::Bones),
                    tr!("animator.mmd.command.open_bone_column"),
                ),
                act(
                    MmdAction::CloseColumn(Column::Bones),
                    tr!("animator.mmd.command.close_bone_column"),
                ),
                act(
                    MmdAction::OpenColumn(Column::Morphs),
                    tr!("animator.mmd.command.open_morph_column"),
                ),
                act(
                    MmdAction::CloseColumn(Column::Morphs),
                    tr!("animator.mmd.command.close_morph_column"),
                ),
                menu_separator(),
                act(MmdAction::Correct, tr!("animator.mmd.command.correct")),
                act(
                    MmdAction::MorphScale,
                    tr!("animator.mmd.command.morph_scale"),
                ),
                menu_separator(),
                act(
                    MmdAction::CenterBias,
                    tr!("animator.mmd.command.center_bias"),
                ),
                menu_separator(),
                entry(Command::RefineMotion, tr!("animator.command.refine_motion"))
                    .selected(animator.is_refining_open()),
            ],
        )
        .menu(
            tr!("animator.mmd.menu.view"),
            [
                entry(Command::OutputSize, tr!("animator.mmd.command.output_size")),
                crate::caption::reference_menu(animator),
                menu_separator(),
                act(MmdAction::Grid, tr!("animator.mmd.command.axes"))
                    .selected(animator.grid_shown()),
                menu_separator(),
                act(
                    MmdAction::GroundShadow,
                    tr!("animator.mmd.command.ground_shadow"),
                )
                .selected(animator.ground_shadow_shown()),
                act(
                    MmdAction::GroundShadowColor,
                    tr!("animator.mmd.command.ground_shadow_color"),
                ),
                menu_separator(),
                entry(Command::FrameEveryone, tr!("animator.command.frame_all")),
                entry(Command::RestView, tr!("animator.command.rest_view")),
                entry(Command::LookThrough, tr!("animator.command.look_through"))
                    .selected(animator.looking_through().is_some()),
            ],
        )
        .menu(
            tr!("animator.mmd.menu.background"),
            [
                entry(
                    Command::AddAccessory,
                    tr!("animator.mmd.command.add_accessory"),
                ),
                entry(Command::AddStage, tr!("animator.mmd.command.add_stage")),
                entry(Command::AddBoard, tr!("animator.mmd.command.add_board")),
                crate::caption::screen_menu(animator, tr!("animator.mmd.command.add_screen")),
                entry(Command::AddMirror, tr!("animator.mmd.command.add_mirror")),
                entry(Command::AddCamera, tr!("animator.mmd.command.add_camera")),
            ],
        )
        .menu(
            tr!("animator.mmd.menu.facial"),
            [
                act(
                    MmdAction::DropPanel(Panel::Mouth),
                    tr!("animator.mmd.command.drop_lips"),
                ),
                act(MmdAction::ShiftLips, tr!("animator.mmd.command.shift_lips")),
                menu_separator(),
                act(
                    MmdAction::DropPanel(Panel::Eye),
                    tr!("animator.mmd.command.drop_eyes"),
                ),
                act(MmdAction::Blinks, tr!("animator.mmd.command.blinks")),
                menu_separator(),
                act(
                    MmdAction::DropPanel(Panel::Eyebrow),
                    tr!("animator.mmd.command.drop_brows"),
                ),
                menu_separator(),
                act(
                    MmdAction::ResetMorphs,
                    tr!("animator.mmd.command.reset_morphs"),
                ),
                menu_separator(),
                act(
                    MmdAction::RegisterMorphs,
                    tr!("animator.mmd.command.register_morphs"),
                ),
            ],
        )
        .menu(
            tr!("animator.mmd.menu.physics"),
            [
                entry(
                    Command::Physics(true),
                    tr!("animator.mmd.command.physics_on"),
                )
                .selected(animator.is_physics_enabled()),
                entry(
                    Command::Physics(false),
                    tr!("animator.mmd.command.physics_off"),
                )
                .selected(!animator.is_physics_enabled()),
                menu_separator(),
                entry(
                    Command::ResetPhysics,
                    tr!("animator.mmd.command.reset_bodies"),
                ),
                menu_separator(),
                act(
                    MmdAction::PhysicsBones,
                    tr!("animator.mmd.command.physics_bones"),
                ),
                act(
                    MmdAction::PhysicsKeys,
                    tr!("animator.mmd.command.physics_keys"),
                ),
                act(
                    MmdAction::SetPhysicsKeys(true),
                    tr!("animator.mmd.command.physics_keys_on"),
                ),
                act(
                    MmdAction::SetPhysicsKeys(false),
                    tr!("animator.mmd.command.physics_keys_off"),
                ),
            ],
        )
        .menu(
            tr!("animator.mmd.menu.animator"),
            [
                entry(
                    Command::SwitchLayout,
                    tr!("animator.mmd.command.studio_layout"),
                ),
                menu_separator(),
                entry(Command::SwitchMode, tr!("animator.command.easy_mode"))
                    .selected(animator.mode() == Mode::Easy),
                menu_separator(),
                entry(Command::Library, tr!("animator.command.library"))
                    .selected(animator.is_library_open()),
                entry(Command::Inspector, tr!("animator.command.inspector"))
                    .selected(animator.is_inspector_open()),
                entry(Command::NodeDock, tr!("animator.command.node_dock"))
                    .selected(animator.dock().shows_nodes()),
                entry(Command::SoundDock, tr!("animator.command.sound_dock"))
                    .selected(animator.dock().shows_sound()),
                menu_separator(),
                entry(Command::AddLiquid, tr!("animator.command.add_liquid")),
                entry(Command::AddTrack, tr!("animator.command.add_track")),
                entry(
                    Command::AddBackdropSound,
                    tr!("animator.command.add_backdrop_sound"),
                ),
                entry(Command::SaveCloth, tr!("animator.command.save_cloth")),
                menu_separator(),
                entry(
                    Command::ResetLook(LookPart::World, Starter::Bare),
                    tr!("animator.command.bare_world"),
                ),
                entry(
                    Command::ResetLook(LookPart::World, Starter::Cinematic),
                    tr!("animator.command.cinematic_world"),
                ),
                entry(
                    Command::ResetLook(LookPart::Composite, Starter::Bare),
                    tr!("animator.command.bare_composite"),
                ),
                entry(
                    Command::ResetLook(LookPart::Composite, Starter::Cinematic),
                    tr!("animator.command.cinematic_composite"),
                ),
                menu_separator(),
                entry(Command::ConnectAssistants, rikka_assist_connect::label()),
            ],
        )
}
