use animate_body::Side;
use animate_solve::{Handle, JointAxis};
use rikka_i18n::{Label, tr};

use crate::easy::{Dial, Marker};

pub(crate) fn marker(marker: Marker) -> Label {
    match marker {
        Marker::Eyes => tr!("animate.marker.eyes"),
        Marker::Mouth => tr!("animate.marker.mouth"),
        Marker::Finger(finger_marker) => animate_ui::sided_label(
            finger_marker.side(),
            animate_ui::finger_label(finger_marker.digit()),
        ),
        Marker::Handle(handle) => animate_ui::handle_label(handle),
    }
}

pub(crate) fn dial(handle: Handle, dial: Dial) -> Label {
    match dial {
        Dial::Axis(dof) => animate_ui::joint_axis_label(handle, dof),
        Dial::View => tr!("animate.dial.view"),
        Dial::Ball => tr!("animate.dial.free"),
    }
}

pub(crate) fn turned(axis: JointAxis, angle: f32) -> Label {
    tr!(
        "animate.dial.turned",
        axis = animate_ui::joint_axis_label(axis.handle(), axis.dof()).as_str(),
        angle = animate_ui::degrees(angle).as_str()
    )
}

pub(crate) fn grasp(side: Side) -> Label {
    tr!(
        "animate.hold.grasp",
        hand = animate_ui::holding_hand_label(side).as_str()
    )
}
