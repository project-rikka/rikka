use animator_cast::Subject;
use animator_library_browser::Shelving;
use animator_timeline::{READOUT_WIDTH, Readout};
use rikka_app::prelude::*;
use rikka_widgets::row;

use crate::animator::Animator;
use crate::command::Command;
use crate::wording;

const GLYPH: f32 = 18.0;
const PICKER_WIDTH: f32 = 200.0;
const VOLUME_WIDTH: f32 = 96.0;
const NOTICE_WIDTH: f32 = 320.0;
const READOUT_HEIGHT: f32 = 28.0;

pub(crate) fn bar(animator: &Animator) -> impl View {
    let transport = animator.transport();
    let removable = match animator.subject() {
        Some(Subject::Figure(_) | Subject::Emitter(_)) => true,
        Some(Subject::Stage | Subject::Accessory(_)) => true,
        Some(Subject::Camera) => animator.has_camera(),
        Some(Subject::Look) => true,
        Some(Subject::Wind) => !animator.cast().wind().motion.is_empty(),
        Some(Subject::Sound(_)) => true,
        None => false,
    };
    let clearable = match animator.subject() {
        Some(Subject::Figure(id)) => animator
            .cast()
            .figure(id)
            .is_some_and(|figure| figure.has_motion()),
        Some(subject @ (Subject::Stage | Subject::Accessory(_))) => animator
            .cast()
            .prop(subject)
            .is_some_and(|track| !track.prop.is_still()),
        Some(Subject::Sound(id)) => animator
            .cast()
            .sound_track(id)
            .is_some_and(|track| !track.automation().tracks().is_empty()),
        _ => false,
    };
    let (play, playing) = match transport.is_playing() {
        true => (MaterialSymbol::PAUSE, tr!("animator.command.pause")),
        false => (MaterialSymbol::PLAY_ARROW, tr!("animator.command.play")),
    };
    let register = match animator.has_unregistered() {
        true => ButtonVariant::Primary,
        false => ButtonVariant::Ghost,
    };

    let bar = toolbar()
        .divided()
        .gap(Space::TIGHT)
        .padding(Inset::xy(8.0, 4.0))
        .group(
            tool_group([
                Command::Library
                    .tool(
                        MaterialSymbol::PHOTO_LIBRARY,
                        tr!("animator.command.library"),
                        animator,
                    )
                    .checked(animator.is_library_open())
                    .into(),
                subject_picker(animator),
                Command::Add
                    .tool(MaterialSymbol::ADD, tr!("animator.tip.add"), animator)
                    .into(),
                Command::AddLiquid
                    .tool(
                        MaterialSymbol::WATER_DROP,
                        tr!("animator.command.add_liquid"),
                        animator,
                    )
                    .into(),
                tool_button(
                    MaterialSymbol::DELETE_SWEEP,
                    tr!("animator.tip.clear_motion"),
                )
                .enabled(clearable)
                .on_press(|animator: &mut Animator| animator.clear_motion())
                .into(),
                tool_button(MaterialSymbol::CLOSE, tr!("animator.tip.remove_subject"))
                    .enabled(removable)
                    .on_press(|animator: &mut Animator| animator.remove_subject())
                    .into(),
            ])
            .priority(ToolPriority::High),
        )
        .group(
            tool_group([
                Command::Register
                    .tool(
                        MaterialSymbol::ADD_DIAMOND,
                        tr!("animator.command.register"),
                        animator,
                    )
                    .variant(register),
                Command::ResetPose.tool(
                    MaterialSymbol::RESTART_ALT,
                    tr!("animator.command.reset_pose"),
                    animator,
                ),
            ])
            .priority(ToolPriority::High),
        )
        .group(
            tool_group([
                Command::GoToStart
                    .tool(
                        MaterialSymbol::FIRST_PAGE,
                        tr!("animator.command.go_to_start"),
                        animator,
                    )
                    .into(),
                Command::PreviousKey
                    .tool(
                        MaterialSymbol::SKIP_PREVIOUS,
                        tr!("animator.command.previous_key"),
                        animator,
                    )
                    .into(),
                Command::StepBack
                    .tool(
                        MaterialSymbol::CHEVRON_LEFT,
                        tr!("animator.command.step_back"),
                        animator,
                    )
                    .into(),
                Command::PlayPause
                    .tool(play, playing, animator)
                    .variant(ButtonVariant::Primary)
                    .into(),
                Command::StepForward
                    .tool(
                        MaterialSymbol::CHEVRON_RIGHT,
                        tr!("animator.command.step_forward"),
                        animator,
                    )
                    .into(),
                Command::NextKey
                    .tool(
                        MaterialSymbol::SKIP_NEXT,
                        tr!("animator.command.next_key"),
                        animator,
                    )
                    .into(),
                Command::GoToEnd
                    .tool(
                        MaterialSymbol::LAST_PAGE,
                        tr!("animator.command.go_to_end"),
                        animator,
                    )
                    .into(),
                Command::Repeat
                    .tool(
                        MaterialSymbol::REPEAT,
                        tr!("animator.command.repeat"),
                        animator,
                    )
                    .checked(transport.repeats())
                    .into(),
                tool_item(
                    Element::new(Readout::new(transport))
                        .width(READOUT_WIDTH)
                        .height(READOUT_HEIGHT),
                ),
            ])
            .priority(ToolPriority::Pinned),
        )
        .spacer();
    let bar = match animator.notice() {
        Some(notice) => bar.group(tool_group([notice_tool(notice.clone())]).keyed("notice")),
        None => bar,
    };
    match animator.arrangement().is_empty() {
        false => bar.group(
            monitor_tools(transport.monitor_volume())
                .priority(ToolPriority::Low)
                .keyed("sound"),
        ),
        true => bar,
    }
}

fn subject_picker(animator: &Animator) -> ToolItem {
    let cast = animator.cast();
    let subjects = cast.subjects();
    let chosen = animator
        .subject()
        .and_then(|subject| subjects.iter().position(|candidate| *candidate == subject));
    let labels: Vec<Label> = subjects
        .iter()
        .map(|subject| match subject {
            Subject::Figure(id) => cast
                .figure(*id)
                .map_or_else(Label::default, |figure| Label::from(figure.name.as_str())),
            Subject::Emitter(id) => cast
                .emitter(*id)
                .map_or_else(Label::default, |emitter| Label::from(emitter.name.as_str())),
            Subject::Camera => tr!("animator.subject.camera"),
            Subject::Look => tr!("animator.subject.look"),
            Subject::Wind => tr!("animator.subject.wind"),
            Subject::Sound(id) => cast
                .sound_track(*id)
                .map_or_else(Label::default, |track| Label::from(track.name())),
            Subject::Stage | Subject::Accessory(_) => {
                cast.prop(*subject).map_or_else(Label::default, |track| {
                    wording::prop_subject(track.prop.kind, &track.prop.name)
                })
            }
        })
        .collect();
    let choose = |animator: &mut Animator, chosen: usize| animator.choose_subject(chosen);
    let picker = combo(chosen)
        .options(labels.clone())
        .placeholder(tr!("animator.subject.none"))
        .on_select(choose)
        .focusless()
        .control_size(ControlSize::Small)
        .width(PICKER_WIDTH);
    tool_item(picker).overflow([menu_item(tr!("animator.tip.subject"))
        .icon(MaterialSymbol::CATEGORY)
        .choices(labels, chosen, choose)])
}

fn notice_tool(notice: Label) -> ToolItem {
    let danger = palette().danger;
    let dismiss = |animator: &mut Animator| animator.dismiss_notice();
    let view = row! {
        icon(MaterialSymbol::WARNING)
            .extent(Length::px(GLYPH))
            .color(danger);
        motion::swap(
            notice.to_string(),
            text(notice.clone()).caption().color(danger).no_wrap(),
        )
        .shrink(1.0);
        tool_button(MaterialSymbol::CLOSE, tr!("animator.tip.dismiss")).on_press(dismiss);
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .max_width(NOTICE_WIDTH);
    tool_item(view).overflow([menu_item(notice)
        .icon(MaterialSymbol::WARNING)
        .on_press(dismiss)])
}

fn monitor_tools(volume: f32) -> ToolGroup {
    let change = |animator: &mut Animator, volume: f32| animator.set_monitor_volume(volume);
    let level = row! {
        icon(MaterialSymbol::VOLUME_UP).extent(Length::px(GLYPH));
        slider(volume)
            .range(0.0..=1.0)
            .control_size(ControlSize::Small)
            .on_change(change)
            .width(VOLUME_WIDTH);
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center);
    let menu = menu_slider(tr!("animator.tip.volume"), volume, 0.0..=1.0)
        .icon(MaterialSymbol::VOLUME_UP)
        .on_change(change);
    tool_group([tool_item(level).overflow([menu])])
}
