use animator_body::Side;
use animator_cast::SurfacePurpose;
use animator_solve::{Handle, JointAxis};
use rikka_i18n::{Label, tr};

use crate::easy::{Dial, Marker};

pub(crate) fn marker(marker: Marker) -> Label {
    match marker {
        Marker::Eyes => tr!("animator.marker.eyes"),
        Marker::Mouth => tr!("animator.marker.mouth"),
        Marker::Finger(finger_marker) => animator_ui::sided_label(
            finger_marker.side(),
            animator_ui::finger_label(finger_marker.digit()),
        ),
        Marker::Handle(handle) => animator_ui::handle_label(handle),
    }
}

pub(crate) fn dial(handle: Handle, dial: Dial) -> Label {
    match dial {
        Dial::Axis(dof) => animator_ui::joint_axis_label(handle, dof),
        Dial::View => tr!("animator.dial.view"),
        Dial::Ball => tr!("animator.dial.free"),
    }
}

pub(crate) fn turned(axis: JointAxis, angle: f32) -> Label {
    tr!(
        "animator.dial.turned",
        axis = animator_ui::joint_axis_label(axis.handle(), axis.dof()).as_str(),
        angle = animator_ui::degrees(angle).as_str()
    )
}

pub(crate) fn surface_hint(purpose: SurfacePurpose) -> Label {
    match purpose {
        SurfacePurpose::Screen(_) => tr!("animator.surface.screen"),
        SurfacePurpose::Lens(_) => tr!("animator.surface.lens"),
        SurfacePurpose::HangPoint(_) => tr!("animator.surface.hang_point"),
        SurfacePurpose::Lay(_) => tr!("animator.surface.lay"),
    }
}

pub(crate) fn surface_cancel() -> Label {
    tr!("animator.surface.cancel")
}

pub(crate) fn grasp(side: Side) -> Label {
    tr!(
        "animator.hold.grasp",
        hand = animator_ui::holding_hand_label(side).as_str()
    )
}
