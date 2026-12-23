use animator_ui::{heading, labelled, toggle};
use rikka_app::prelude::*;
use rikka_widgets::column;

use crate::Desk;

pub(super) fn automation(desk: Desk<'_>) -> impl View {
    let automation = desk.automation().unwrap_or_default();
    let jiggle = desk.controls().jiggle_draft.unwrap_or(automation.jiggle);
    column! {
        heading(tr!("animator.easy.automation"));
        labelled(
            tr!("animator.easy.jiggle"),
            slider(jiggle)
                .control_size(ControlSize::Small)
                .on_change(desk.act_with(move |studio, jiggle: f32| {
                    studio.controls_mut().jiggle_draft = Some(jiggle);
                }))
                .on_commit(desk.act_with(move |studio, jiggle: f32| {
                    studio.controls_mut().jiggle_draft = None;
                    studio.automate(&mut |automation| automation.jiggle = jiggle);
                }))
                .fill_width(),
            None,
        );
        toggle(
            tr!("animator.easy.auto_blink"),
            automation.blink,
            desk.act_with(move |studio, on: bool| studio.automate(&mut |automation| automation.blink = on)),
        );
        toggle(
            tr!("animator.easy.limits"),
            automation.limits,
            desk.act_with(move |studio, on: bool| studio.automate(&mut |automation| automation.limits = on)),
        );
        toggle(
            tr!("animator.easy.motion_paths"),
            desk.controls().paths,
            desk.act_with(move |studio, on: bool| studio.controls_mut().paths = on),
        );
    }
    .gap(Space::TIGHT)
    .fill_width()
}
