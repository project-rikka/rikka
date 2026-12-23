use animator_document::ReferenceVideo;
use animator_inspector::PropEditing;
use animator_library_browser::Shelving;
use animator_motion::Mode;
use rikka_app::prelude::*;
use rikka_widgets::row;

use crate::animator::{Animator, LookPart, REFERENCE_OPACITY_STEP, Starter};
use crate::command::Command;
use crate::wording;

const GLYPH: f32 = 18.0;
const SPINNER: f32 = 16.0;

pub(crate) fn bar(animator: &Animator) -> Option<CaptionBar> {
    let bar = caption().leading(
        row! {
            icon(MaterialSymbol::ANIMATION)
                .extent(Length::px(GLYPH))
                .color(palette().accent);
            match animator.is_mmd() {
                true => crate::mmd::menus(animator),
                false => menus(animator),
            };
            scene_title(animator);
            if animator.is_loading() || animator.is_refining() {
                spinner().extent(Length::px(SPINNER));
            }
        }
        .gap(Space::SNUG)
        .align_items(Align::Center),
    );
    Some(bar.into())
}

pub(crate) fn window_title(animator: &Animator) -> Label {
    tr!(
        "animator.window_title",
        scene = scene_label(animator).to_string().as_str()
    )
}

fn scene_label(animator: &Animator) -> Label {
    let name = animator.scene_name();
    match animator.is_modified() {
        true => tr!("animator.scene.modified", name = name.as_str()),
        false => Label::from(name),
    }
}

fn scene_title(animator: &Animator) -> impl View {
    let label = scene_label(animator);
    motion::swap(label.to_string(), text(label).caption().muted().no_wrap())
}

pub(crate) fn reference_menu(animator: &Animator) -> MenuItem {
    let entry = |command: Command, label: Label| command.entry(label, animator);
    let reference = animator.reference();
    let chosen = reference.video().is_some();
    let opacity = reference
        .video()
        .map_or(ReferenceVideo::OPACITY, |video| video.opacity);
    let start = animator.reference_start_frame().unwrap_or(0.0);
    let reach = animator.reference_reach();
    menu_item(tr!("animator.reference.menu")).items([
        entry(
            Command::ChooseReference,
            tr!("animator.command.choose_reference"),
        ),
        entry(
            Command::ShowReference,
            tr!("animator.command.show_reference"),
        )
        .selected(reference.is_shown()),
        menu_separator(),
        menu_slider(
            tr!(
                "animator.reference.opacity",
                percent = (opacity * 100.0).round() as i64
            ),
            opacity,
            0.0..=1.0,
        )
        .step(REFERENCE_OPACITY_STEP)
        .enabled(chosen)
        .on_change(|animator: &mut Animator, opacity: f32| {
            animator.set_reference_opacity(opacity);
        }),
        menu_slider(
            tr!("animator.reference.start", frame = start as i64),
            start,
            -reach..=reach,
        )
        .step(1.0)
        .enabled(chosen)
        .on_change(|animator: &mut Animator, frame: f32| {
            animator.set_reference_start(frame);
        }),
        entry(
            Command::StartReferenceHere,
            tr!("animator.command.start_reference_here"),
        ),
        menu_separator(),
        entry(
            Command::ClearReference,
            tr!("animator.command.clear_reference"),
        ),
    ])
}

pub(crate) fn screen_menu(animator: &Animator, label: Label) -> MenuItem {
    let picks = animator_ui::screen_picks(&animator.camera_names(), |label, pick| {
        menu_item(label).on_press(move |animator: &mut Animator| animator.add_screen(pick.clone()))
    });
    menu_item(label).submenu(true).items(picks)
}

fn menus(animator: &Animator) -> MenuBar {
    let transport = animator.transport();
    let play = match transport.is_playing() {
        true => tr!("animator.command.pause"),
        false => tr!("animator.command.play"),
    };
    let entry = |command: Command, label: Label| command.entry(label, animator);
    let physics = |on: bool| {
        entry(Command::Physics(on), wording::physics(on))
            .selected(animator.is_physics_enabled() == on)
    };
    menu_bar()
        .menu(
            tr!("animator.menu.file"),
            [
                entry(Command::NewScene, tr!("animator.command.new_scene")),
                entry(Command::OpenScene, tr!("animator.command.open_scene")),
                entry(Command::SaveScene, tr!("animator.command.save_scene")),
                entry(Command::SaveSceneAs, tr!("animator.command.save_scene_as")),
                entry(Command::CollectScene, tr!("animator.command.collect_scene")),
                menu_separator(),
                entry(Command::AddStage, tr!("animator.command.add_stage")),
                entry(Command::AddAccessory, tr!("animator.command.add_accessory")),
                entry(Command::AddBoard, tr!("animator.command.add_board")),
                screen_menu(animator, tr!("animator.command.add_screen")),
                entry(Command::AddMirror, tr!("animator.command.add_mirror")),
                entry(Command::AddCamera, tr!("animator.command.add_camera")),
                menu_separator(),
                entry(Command::SaveCloth, tr!("animator.command.save_cloth")),
                entry(Command::ExportMotion, tr!("animator.command.export_motion")),
                entry(Command::ExportVideo, tr!("animator.command.export_video")),
                menu_separator(),
                entry(Command::ConnectAssistants, rikka_assist_connect::label()),
                menu_separator(),
                entry(Command::Close, tr!("animator.command.close")),
            ],
        )
        .menu(
            tr!("animator.menu.edit"),
            [
                entry(Command::Undo, tr!("animator.command.undo")),
                entry(Command::Redo, tr!("animator.command.redo")),
                menu_separator(),
                entry(Command::Cut, wording::cut(animator.picking())),
                entry(Command::Copy, wording::copy(animator.picking())),
                entry(
                    Command::Paste,
                    wording::paste(animator.pasting().unwrap_or(animator.picking())),
                ),
                entry(Command::DeleteKeys, wording::delete(animator.picking())),
                entry(Command::Duplicate, tr!("animator.command.duplicate_clips")),
                menu_separator(),
                entry(Command::Register, tr!("animator.command.register")),
                entry(Command::ResetPose, tr!("animator.command.reset_pose")),
                entry(Command::Pin, tr!("animator.command.pin")),
                entry(Command::ReleaseHold, tr!("animator.command.release_hold")),
                menu_separator(),
                entry(Command::RefineMotion, tr!("animator.command.refine_motion"))
                    .selected(animator.is_refining_open()),
                menu_separator(),
                entry(Command::AddTrack, tr!("animator.command.add_track")),
                entry(
                    Command::AddBackdropSound,
                    tr!("animator.command.add_backdrop_sound"),
                ),
                entry(Command::SplitClips, tr!("animator.command.split_clips")),
                menu_separator(),
                entry(Command::AddLiquid, tr!("animator.command.add_liquid")),
                entry(
                    Command::DuplicateLiquid,
                    tr!("animator.command.duplicate_liquid"),
                ),
                menu_separator(),
                entry(Command::SwitchMode, tr!("animator.command.easy_mode"))
                    .selected(animator.mode() == Mode::Easy),
            ],
        )
        .menu(
            tr!("animator.menu.view"),
            [
                entry(Command::FrameEveryone, tr!("animator.command.frame_all")),
                entry(Command::RestView, tr!("animator.command.rest_view")),
                entry(Command::LookThrough, tr!("animator.command.look_through"))
                    .selected(animator.looking_through().is_some()),
                menu_separator(),
                entry(Command::OutputSize, tr!("animator.command.output_size")),
                reference_menu(animator),
                menu_separator(),
                entry(Command::Library, tr!("animator.command.library"))
                    .selected(animator.is_library_open()),
                entry(Command::Inspector, tr!("animator.command.inspector"))
                    .selected(animator.is_inspector_open()),
                entry(Command::NodeDock, tr!("animator.command.node_dock"))
                    .selected(animator.dock().shows_nodes()),
                entry(Command::SoundDock, tr!("animator.command.sound_dock"))
                    .selected(animator.dock().shows_sound()),
                entry(Command::SplitDock, wording::split_dock(animator.dock().tab))
                    .selected(animator.dock().split),
                entry(Command::Snapping, tr!("animator.command.snapping"))
                    .selected(animator.sound_board().snaps()),
                menu_separator(),
                entry(Command::ZoomIn, tr!("animator.command.zoom_in")),
                entry(Command::ZoomOut, tr!("animator.command.zoom_out")),
                entry(Command::ZoomToFit, tr!("animator.command.zoom_to_fit")),
                menu_separator(),
                entry(Command::SwitchLayout, tr!("animator.command.mmd_layout")),
            ],
        )
        .menu(
            tr!("animator.menu.look"),
            [
                entry(
                    Command::ResetLook(LookPart::World, Starter::Bare),
                    tr!("animator.command.bare_world"),
                ),
                entry(
                    Command::ResetLook(LookPart::World, Starter::Cinematic),
                    tr!("animator.command.cinematic_world"),
                ),
                menu_separator(),
                entry(
                    Command::ResetLook(LookPart::Composite, Starter::Bare),
                    tr!("animator.command.bare_composite"),
                ),
                entry(
                    Command::ResetLook(LookPart::Composite, Starter::Cinematic),
                    tr!("animator.command.cinematic_composite"),
                ),
            ],
        )
        .menu(
            tr!("animator.menu.playback"),
            [
                entry(Command::PlayPause, play),
                entry(Command::Repeat, tr!("animator.command.repeat"))
                    .selected(transport.repeats()),
                menu_separator(),
                entry(Command::StepBack, tr!("animator.command.step_back")),
                entry(Command::StepForward, tr!("animator.command.step_forward")),
                entry(Command::LeapBack, tr!("animator.command.leap_back")),
                entry(Command::LeapForward, tr!("animator.command.leap_forward")),
                menu_separator(),
                entry(Command::PreviousKey, tr!("animator.command.previous_key")),
                entry(Command::NextKey, tr!("animator.command.next_key")),
                entry(Command::GoToStart, tr!("animator.command.go_to_start")),
                entry(Command::GoToEnd, tr!("animator.command.go_to_end")),
            ],
        )
        .menu(
            tr!("animator.menu.physics"),
            [
                physics(false),
                physics(true),
                menu_separator(),
                entry(Command::ResetPhysics, tr!("animator.command.reset_physics")),
                menu_separator(),
                entry(
                    Command::Liquids(!animator.pours()),
                    tr!("animator.command.compute_liquids"),
                )
                .selected(animator.pours()),
                entry(
                    Command::RecomputeLiquids,
                    tr!("animator.command.recompute_liquids"),
                ),
            ],
        )
}
