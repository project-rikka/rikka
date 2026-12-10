use animator_cast::BoneTool;
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::chrome::{latch, push, section};
use crate::console::Desk;
use crate::vocabulary::{Section, Shortcut};

const WIDTH: f32 = 240.0;

pub(crate) fn bone(desk: Desk<'_>) -> Element {
    let tool = desk.mmd().tool;
    let still = !desk.transport().is_playing();
    let tip =
        |label: Label, shortcut: Shortcut| Tooltip::new(label).shortcut(desk.shortcut(shortcut));
    let tool_button = |label: Label, hint: Label, chosen: BoneTool| {
        latch(label, tool == chosen)
            .on_press(desk.act(move |console| console.set_tool(chosen)))
            .tooltip(tip(hint, Shortcut::Tool(chosen)))
            .grow(1.0)
    };
    let body = column! {
        row! {
            tool_button(tr!("animator.mmd.bone.select"), tr!("animator.mmd.tip.select"), BoneTool::Select);
            tool_button(tr!("animator.mmd.bone.rotate"), tr!("animator.mmd.tip.rotate"), BoneTool::Rotate);
            tool_button(tr!("animator.mmd.bone.move"), tr!("animator.mmd.tip.move"), BoneTool::Move);
        }
        .gap(Space::TIGHT)
        .fill_width();
        row! {
            tool_button(tr!("animator.mmd.bone.box"), tr!("animator.mmd.tip.box"), BoneTool::Box);
            push(tr!("animator.mmd.bone.all"))
                .on_press(desk.act(|console| console.pick_all_bones()))
                .tooltip(tip(tr!("animator.mmd.tip.all"), Shortcut::AllBones))
                .grow(1.0);
            push(tr!("animator.mmd.bone.unregistered"))
                .on_press(desk.act(|console| console.pick_unregistered_bones()))
                .tooltip(tip(tr!("animator.mmd.tip.unregistered"), Shortcut::UnregisteredBones))
                .grow(1.0);
        }
        .gap(Space::TIGHT)
        .fill_width();
        row! {
            push(tr!("animator.mmd.bone.copy"))
                .enabled(still)
                .on_press(desk.act(|console| console.copy_pose()))
                .tooltip(tr!("animator.mmd.tip.copy_pose"))
                .grow(1.0);
            push(tr!("animator.mmd.bone.paste"))
                .enabled(desk.can_paste_pose())
                .on_press(desk.act(|console| console.paste_pose(false)))
                .grow(1.0);
            push(tr!("animator.mmd.bone.mirrored_paste"))
                .enabled(desk.can_paste_pose())
                .on_press(desk.act(|console| console.paste_pose(true)))
                .tooltip(tr!("animator.mmd.tip.mirrored_pose"))
                .grow(1.0);
        }
        .gap(Space::TIGHT)
        .fill_width();
        spacer().grow(1.0);
        row! {
            latch(tr!("animator.mmd.bone.register"), desk.has_unregistered())
                .enabled(desk.can_register())
                .on_press(desk.act(|console| console.register()))
                .tooltip(tip(tr!("animator.mmd.tip.register"), Shortcut::Register))
                .grow(1.0);
            latch(tr!("animator.mmd.bone.physics"), desk.mmd().physics_keys)
                .on_press(desk.act(|console| {
                    let controls = console.mmd_mut();
                    controls.physics_keys = !controls.physics_keys;
                }))
                .tooltip(tr!("animator.mmd.tip.physics"))
                .grow(1.0);
            push(tr!("animator.mmd.bone.reset"))
                .enabled(still)
                .on_press(desk.act(|console| console.reset_bones()))
                .tooltip(tr!("animator.mmd.tip.reset_bones"))
                .grow(1.0);
        }
        .gap(Space::TIGHT)
        .fill_width();
    }
    .gap(Space::TIGHT)
    .fill();
    section(desk, Section::Bone, WIDTH, body)
}
