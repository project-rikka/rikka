use animate_cast::Mode;
use animate_library_browser::Shelving;
use rikka_app::prelude::*;
use rikka_widgets::row;

use crate::animate::{Animate, LookPart, Starter};
use crate::command::Command;
use crate::wording;

const GLYPH: f32 = 18.0;
const SPINNER: f32 = 16.0;

pub(crate) fn bar(animate: &Animate) -> Option<CaptionBar> {
    let bar = caption().leading(
        row! {
            icon(MaterialSymbol::ANIMATION)
                .extent(Length::px(GLYPH))
                .color(palette().accent);
            menus(animate);
            scene_title(animate);
            if animate.is_loading() {
                spinner().extent(Length::px(SPINNER));
            }
        }
        .gap(Space::SNUG)
        .align_items(Align::Center),
    );
    Some(bar.into())
}

pub(crate) fn window_title(animate: &Animate) -> Label {
    tr!(
        "animate.window_title",
        scene = scene_label(animate).to_string().as_str()
    )
}

fn scene_label(animate: &Animate) -> Label {
    let name = animate.scene_name();
    match animate.is_modified() {
        true => tr!("animate.scene.modified", name = name.as_str()),
        false => Label::from(name),
    }
}

fn scene_title(animate: &Animate) -> impl View {
    let label = scene_label(animate);
    motion::swap(label.to_string(), text(label).caption().muted().no_wrap())
}

fn menus(animate: &Animate) -> MenuBar {
    let transport = animate.transport();
    let play = match transport.is_playing() {
        true => tr!("animate.command.pause"),
        false => tr!("animate.command.play"),
    };
    let entry = |command: Command, label: Label| command.entry(label, animate);
    let physics = |on: bool| {
        entry(Command::Physics(on), wording::physics(on))
            .selected(animate.is_physics_enabled() == on)
    };
    menu_bar()
        .menu(
            tr!("animate.menu.file"),
            [
                entry(Command::NewScene, tr!("animate.command.new_scene")),
                entry(Command::OpenScene, tr!("animate.command.open_scene")),
                entry(Command::SaveScene, tr!("animate.command.save_scene")),
                entry(Command::SaveSceneAs, tr!("animate.command.save_scene_as")),
                entry(Command::CollectScene, tr!("animate.command.collect_scene")),
                menu_separator(),
                entry(Command::AddStage, tr!("animate.command.add_stage")),
                entry(Command::AddAccessory, tr!("animate.command.add_accessory")),
                menu_separator(),
                entry(Command::SaveCloth, tr!("animate.command.save_cloth")),
                entry(Command::ExportMotion, tr!("animate.command.export_motion")),
                entry(Command::ExportVideo, tr!("animate.command.export_video")),
                menu_separator(),
                entry(Command::Close, tr!("animate.command.close")),
            ],
        )
        .menu(
            tr!("animate.menu.edit"),
            [
                entry(Command::Undo, tr!("animate.command.undo")),
                entry(Command::Redo, tr!("animate.command.redo")),
                menu_separator(),
                entry(Command::Cut, wording::cut(animate.picking())),
                entry(Command::Copy, wording::copy(animate.picking())),
                entry(
                    Command::Paste,
                    wording::paste(animate.pasting().unwrap_or(animate.picking())),
                ),
                entry(Command::DeleteKeys, wording::delete(animate.picking())),
                entry(Command::Duplicate, tr!("animate.command.duplicate_clips")),
                menu_separator(),
                entry(Command::Register, tr!("animate.command.register")),
                entry(Command::ResetPose, tr!("animate.command.reset_pose")),
                entry(Command::Pin, tr!("animate.command.pin")),
                entry(Command::ReleaseHold, tr!("animate.command.release_hold")),
                menu_separator(),
                entry(Command::AddTrack, tr!("animate.command.add_track")),
                entry(Command::SplitClips, tr!("animate.command.split_clips")),
                menu_separator(),
                entry(Command::AddLiquid, tr!("animate.command.add_liquid")),
                entry(
                    Command::DuplicateLiquid,
                    tr!("animate.command.duplicate_liquid"),
                ),
                menu_separator(),
                entry(Command::SwitchMode, tr!("animate.command.easy_mode"))
                    .selected(animate.mode() == Mode::Easy),
            ],
        )
        .menu(
            tr!("animate.menu.view"),
            [
                entry(Command::FrameEveryone, tr!("animate.command.frame_all")),
                entry(Command::RestView, tr!("animate.command.rest_view")),
                menu_separator(),
                entry(Command::OutputSize, tr!("animate.command.output_size")),
                menu_separator(),
                entry(Command::Library, tr!("animate.command.library"))
                    .selected(animate.is_library_open()),
                entry(Command::Inspector, tr!("animate.command.inspector"))
                    .selected(animate.is_inspector_open()),
                entry(Command::EffectsDock, tr!("animate.command.effects_dock"))
                    .selected(animate.dock().shows_effects()),
                entry(Command::SoundDock, tr!("animate.command.sound_dock"))
                    .selected(animate.dock().shows_sound()),
                entry(Command::SplitDock, wording::split_dock(animate.dock().tab))
                    .selected(animate.dock().split),
                entry(Command::Snapping, tr!("animate.command.snapping"))
                    .selected(animate.sound_board().snaps()),
                menu_separator(),
                entry(Command::ZoomIn, tr!("animate.command.zoom_in")),
                entry(Command::ZoomOut, tr!("animate.command.zoom_out")),
                entry(Command::ZoomToFit, tr!("animate.command.zoom_to_fit")),
            ],
        )
        .menu(
            tr!("animate.menu.look"),
            [
                entry(
                    Command::ResetLook(LookPart::World, Starter::Bare),
                    tr!("animate.command.bare_world"),
                ),
                entry(
                    Command::ResetLook(LookPart::World, Starter::Cinematic),
                    tr!("animate.command.cinematic_world"),
                ),
                menu_separator(),
                entry(
                    Command::ResetLook(LookPart::Composite, Starter::Bare),
                    tr!("animate.command.bare_composite"),
                ),
                entry(
                    Command::ResetLook(LookPart::Composite, Starter::Cinematic),
                    tr!("animate.command.cinematic_composite"),
                ),
            ],
        )
        .menu(
            tr!("animate.menu.playback"),
            [
                entry(Command::PlayPause, play),
                entry(Command::Repeat, tr!("animate.command.repeat")).selected(transport.repeats()),
                menu_separator(),
                entry(Command::StepBack, tr!("animate.command.step_back")),
                entry(Command::StepForward, tr!("animate.command.step_forward")),
                entry(Command::LeapBack, tr!("animate.command.leap_back")),
                entry(Command::LeapForward, tr!("animate.command.leap_forward")),
                menu_separator(),
                entry(Command::PreviousKey, tr!("animate.command.previous_key")),
                entry(Command::NextKey, tr!("animate.command.next_key")),
                entry(Command::GoToStart, tr!("animate.command.go_to_start")),
                entry(Command::GoToEnd, tr!("animate.command.go_to_end")),
            ],
        )
        .menu(
            tr!("animate.menu.physics"),
            [
                physics(false),
                physics(true),
                menu_separator(),
                entry(Command::ResetPhysics, tr!("animate.command.reset_physics")),
                menu_separator(),
                entry(
                    Command::Liquids(!animate.pours()),
                    tr!("animate.command.compute_liquids"),
                )
                .selected(animate.pours()),
                entry(
                    Command::RecomputeLiquids,
                    tr!("animate.command.recompute_liquids"),
                ),
            ],
        )
}
