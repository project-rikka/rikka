use animator_body::{Expression, HandPreset, Panel, Side};
use animator_cloth::{Field, Knob, PhysicsMode, Tool, preset_id};
use animator_edit::Channel;
use animator_fluid::{Aim, Preset, Property, Shape};
use animator_motion::{GazeMode, Tag};
use animator_refine::{Dial, Preset as RefinePreset};
use rikka_i18n::{Label, tr};
use rikka_physics_tailor::Quality;

use crate::card::FaceTab;
use crate::controls::Pane;

pub(crate) fn litres(litres: f32) -> String {
    match litres < 0.1 {
        true => format!("{litres:.3}"),
        false => format!("{litres:.2}"),
    }
}

pub(crate) fn channel(channel: Channel) -> Label {
    match channel {
        Channel::X => tr!("animator.channel.x"),
        Channel::Y => tr!("animator.channel.y"),
        Channel::Z => tr!("animator.channel.z"),
        Channel::Rotation => tr!("animator.channel.rotation"),
        Channel::Distance => tr!("animator.channel.distance"),
        Channel::ViewAngle => tr!("animator.channel.view_angle"),
        Channel::Value => tr!("animator.channel.value"),
    }
}

pub(crate) fn tag(tag: Tag) -> Label {
    match tag {
        Tag::Smooth => tr!("animator.tag.smooth"),
        Tag::Ease => tr!("animator.tag.ease"),
        Tag::Hit => tr!("animator.tag.hit"),
        Tag::Linear => tr!("animator.tag.linear"),
        Tag::Step => tr!("animator.tag.step"),
        Tag::Settle => tr!("animator.tag.settle"),
    }
}

pub(crate) fn refine_dial(dial: Dial) -> Label {
    match dial {
        Dial::Steady => tr!("animator.refine.dial.steady"),
        Dial::Footing => tr!("animator.refine.dial.footing"),
        Dial::Joints => tr!("animator.refine.dial.joints"),
        Dial::Flow => tr!("animator.refine.dial.flow"),
        Dial::Coordination => tr!("animator.refine.dial.coordination"),
        Dial::Balance => tr!("animator.refine.dial.balance"),
        Dial::FollowThrough => tr!("animator.refine.dial.follow_through"),
        Dial::Breath => tr!("animator.refine.dial.breath"),
        Dial::Size => tr!("animator.refine.dial.size"),
        Dial::Snap => tr!("animator.refine.dial.snap"),
    }
}

pub(crate) fn refine_preset(preset: RefinePreset) -> Label {
    match preset {
        RefinePreset::Repair => tr!("animator.refine.preset.repair"),
        RefinePreset::Natural => tr!("animator.refine.preset.natural"),
        RefinePreset::Lively => tr!("animator.refine.preset.lively"),
    }
}

pub(crate) fn hand(preset: HandPreset) -> Label {
    match preset {
        HandPreset::Natural => tr!("animator.hand.natural"),
        HandPreset::Open => tr!("animator.hand.open"),
        HandPreset::Fist => tr!("animator.hand.fist"),
        HandPreset::Peace => tr!("animator.hand.peace"),
        HandPreset::Point => tr!("animator.hand.point"),
        HandPreset::ThumbsUp => tr!("animator.hand.thumbs_up"),
        HandPreset::Ok => tr!("animator.hand.ok"),
        HandPreset::Rock => tr!("animator.hand.rock"),
        HandPreset::Gun => tr!("animator.hand.gun"),
        HandPreset::Relaxed => tr!("animator.hand.relaxed"),
        HandPreset::Pinch => tr!("animator.hand.pinch"),
    }
}

pub(crate) fn eye(side: Side) -> Label {
    match side {
        Side::Left => tr!("animator.gaze.left_eye"),
        Side::Right => tr!("animator.gaze.right_eye"),
    }
}

pub(crate) fn panel(panel: Panel) -> Label {
    match panel {
        Panel::Eyebrow => tr!("animator.morph.eyebrow"),
        Panel::Eye => tr!("animator.morph.eye"),
        Panel::Mouth => tr!("animator.morph.mouth"),
        Panel::Other => tr!("animator.morph.other"),
    }
}

pub(crate) fn face_tab(tab: FaceTab) -> Label {
    match tab {
        FaceTab::Eyes => tr!("animator.card.eyes"),
        FaceTab::Expression => tr!("animator.card.expression"),
        FaceTab::Mouth => tr!("animator.card.mouth"),
    }
}

pub(crate) fn expression(expression: Expression) -> Label {
    match expression {
        Expression::Happy => tr!("animator.face.happy"),
        Expression::Angry => tr!("animator.face.angry"),
        Expression::Sad => tr!("animator.face.sad"),
        Expression::Relaxed => tr!("animator.face.relaxed"),
        Expression::Surprised => tr!("animator.face.surprised"),
        Expression::Blink => tr!("animator.face.blink"),
        Expression::BlinkLeft => tr!("animator.face.blink_left"),
        Expression::BlinkRight => tr!("animator.face.blink_right"),
        Expression::Aa => tr!("animator.face.aa"),
        Expression::Ih => tr!("animator.face.ih"),
        Expression::Ou => tr!("animator.face.ou"),
        Expression::Ee => tr!("animator.face.ee"),
        Expression::Oh => tr!("animator.face.oh"),
    }
}

pub(crate) fn gaze(mode: GazeMode) -> Label {
    match mode {
        GazeMode::Off => tr!("animator.gaze.off"),
        GazeMode::Point => tr!("animator.gaze.point"),
        GazeMode::Camera => tr!("animator.gaze.camera"),
    }
}

pub(crate) fn pane(pane: Pane) -> Label {
    match pane {
        Pane::Motion => tr!("animator.inspector.motion"),
        Pane::Effects => tr!("animator.inspector.effects"),
        Pane::Physics => tr!("animator.inspector.physics"),
    }
}

pub(crate) fn shape(shape: &Shape) -> Label {
    tr!(&format!("animator.liquid.shapes.{}", shape.id()))
}

pub(crate) fn aim(aim: Aim) -> Label {
    tr!(&format!("animator.liquid.aims.{}", aim.id()))
}

pub(crate) fn preset(preset: Preset) -> Label {
    tr!(&format!("animator.liquid.preset.{}", preset.id()))
}

pub(crate) fn property(property: Property) -> Label {
    tr!(&format!("animator.liquid.property.{}", property.id()))
}

pub(crate) fn brush(tool: Tool) -> Label {
    tr!(&format!("animator.cloth.tool.{}", tool.id()))
}

pub(crate) fn knob(knob: Knob) -> Label {
    tr!(&format!("animator.cloth.knob.{}", knob.id()))
}

pub(crate) fn knob_ends(knob: Knob) -> (Label, Label) {
    (
        tr!(&format!("animator.cloth.knob.{}_least", knob.id())),
        tr!(&format!("animator.cloth.knob.{}_most", knob.id())),
    )
}

pub(crate) fn style_field(field: Field) -> Label {
    tr!(&format!("animator.cloth.field.{}", field.id()))
}

pub(crate) fn style_section(section: animator_cloth::FieldSection) -> Label {
    tr!(&format!("animator.cloth.section.{}", section.id()))
}

pub(crate) fn garment(preset: rikka_physics_tailor::Preset) -> Label {
    tr!(&format!("animator.cloth.preset.{}", preset_id(preset)))
}

pub(crate) fn physics_mode(mode: PhysicsMode) -> Label {
    tr!(&format!("animator.physics.mode.{}", mode.id()))
}

pub(crate) fn quality(quality: Quality) -> Label {
    match quality {
        Quality::Low => tr!("animator.cloth.quality.low"),
        Quality::Medium => tr!("animator.cloth.quality.medium"),
        Quality::High => tr!("animator.cloth.quality.high"),
    }
}
