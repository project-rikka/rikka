use animator_body::{Body, HumanPose};
use animator_motion::PoseSample;
use animator_solve::{Handle, JointAxis};
use animator_ui::{glyph, labelled};
use rikka_app::prelude::*;
use rikka_widgets::column;

use crate::cards::{closable, title};
use crate::{Desk, Reach};

const READOUT: f32 = 40.0;

pub(super) fn joint(
    desk: Desk<'_>,
    body: &Body,
    pose_sample: &PoseSample,
    handle: Handle,
) -> Element {
    let limits = desk.limits();
    let pose = &pose_sample.pose;
    let dials = column_of(
        handle
            .axes(body)
            .into_iter()
            .map(|axis| dial(desk.reach(), body, pose, axis, limits)),
    )
    .gap(Space::TIGHT)
    .fill_width();
    let mut actions = vec![
        glyph(MaterialSymbol::RESTART_ALT)
            .ghost()
            .on_press(desk.act(move |studio| studio.reset_joint(handle)))
            .tooltip(tr!("animator.tip.reset"))
            .any(),
    ];
    if handle.side().is_some() {
        actions.push(
            glyph(MaterialSymbol::SWAP_HORIZ)
                .ghost()
                .on_press(desk.act(move |studio| studio.mirror_joint(handle)))
                .tooltip(tr!("animator.card.mirror"))
                .any(),
        );
    }
    let content = column! {
        dials;
        row_of(actions).gap(Space::TIGHT).justify(Justify::End).fill_width();
    }
    .gap(Space::SNUG)
    .fill_width();
    closable(
        motion::swap(handle, title(animator_ui::handle_label(handle))),
        desk.act(|studio| studio.focus_joint(None)),
        motion::through(handle, content),
    )
    .build()
}

fn dial(reach: Reach, body: &Body, pose: &HumanPose, axis: JointAxis, limits: bool) -> Element {
    let angle = axis.angle(body, pose);
    let (low, high) = axis.extent(body, pose, limits);
    let readout = text(animator_ui::degrees(angle))
        .caption()
        .muted()
        .no_wrap()
        .odometer(Counting::Value(f64::from(angle.to_degrees().round())))
        .width(READOUT)
        .any();
    labelled(
        animator_ui::joint_axis_label(axis.handle(), axis.dof()),
        slider(angle.to_degrees())
            .range(low.to_degrees()..=high.to_degrees())
            .control_size(ControlSize::Small)
            .on_change(reach.act_with(move |studio, degrees: f32| {
                studio.set_joint(axis, degrees.to_radians());
            }))
            .fill_width(),
        Some(readout),
    )
}
