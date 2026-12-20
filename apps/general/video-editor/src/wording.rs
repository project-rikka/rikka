use std::path::Path;

use rikka_app::prelude::*;
use rikka_figure::ShapeKind;
use rikka_timeline::{ease_label, family_label};
use rikka_waveform::Scale;
use video_editor_filmstrip::Mode;
use video_editor_project::{
    Action, AnimationPresetKind, Art, Attribute, Change, EffectSlot, Error, Format, Graphic,
    Height, KeyFit, LoopKind, Mismatch, Order, Piece, Placing, Point, Redraw, Region, Smooth,
    Switch, TransitionAlignment, TransitionFamily, TransitionKind, TransitionKnob,
};

use crate::command::Command;
use crate::editor::{EditDirection, PresetSlot};
use crate::probe::ProbeError;
use crate::quality::Quality;
use crate::relink::Refusal;
use crate::tool::Tool;
use crate::transport::Direction;
use crate::trimmer::Trimmer;

pub(crate) fn layer(index: usize) -> Label {
    tr!("video-editor.layer", number = &format!("{index:02}"))
}

pub(crate) fn offline() -> Label {
    tr!("video-editor.monitor.offline")
}

pub(crate) fn format(format: Format) -> String {
    tr!(
        "video-editor.format",
        width = &format.width.to_string(),
        height = &format.height.to_string(),
        rate = &format.rate.to_string()
    )
    .to_string()
}

pub(crate) fn command(command: Command) -> Label {
    match command {
        Command::New => tr!("video-editor.command.new"),
        Command::Open => tr!("video-editor.command.open"),
        Command::Import => tr!("video-editor.command.import"),
        Command::Save => tr!("video-editor.command.save"),
        Command::SaveAs => tr!("video-editor.command.save_as"),
        Command::Export => tr!("video-editor.command.export"),
        Command::ExportFrame => tr!("video-editor.command.export_frame"),
        Command::Quit => tr!("video-editor.command.quit"),
        Command::Undo => tr!("video-editor.command.undo"),
        Command::Redo => tr!("video-editor.command.redo"),
        Command::Cut => tr!("video-editor.command.cut"),
        Command::Copy => tr!("video-editor.command.copy"),
        Command::Paste => tr!("video-editor.command.paste"),
        Command::PasteAttributes => tr!("video-editor.command.paste_attributes"),
        Command::PasteEffects => tr!("video-editor.command.paste_effects"),
        Command::RemoveEffects => tr!("video-editor.command.remove_effects"),
        Command::RelinkMedia => tr!("video-editor.command.relink_media"),
        Command::ReplaceMedia => tr!("video-editor.command.replace_media"),
        Command::SelectAll => tr!("video-editor.command.select_all"),
        Command::Deselect => tr!("video-editor.command.deselect"),
        Command::Delete => tr!("video-editor.command.delete"),
        Command::RippleDelete => tr!("video-editor.command.ripple_delete"),
        Command::Split => tr!("video-editor.command.split"),
        Command::ConnectAssistants => rikka_assist_connect::label(),
        Command::DetachSound => tr!("video-editor.command.detach_sound"),
        Command::Link => tr!("video-editor.command.link"),
        Command::Unlink => tr!("video-editor.command.unlink"),
        Command::Snapping => tr!("video-editor.command.snapping"),
        Command::LinkedSelection => tr!("video-editor.command.linked_selection"),
        Command::PlayPause => tr!("video-editor.command.play_pause"),
        Command::Stop => tr!("video-editor.command.stop"),
        Command::Pause => tr!("video-editor.command.pause"),
        Command::Shuttle(Direction::Forward) => tr!("video-editor.command.shuttle_forward"),
        Command::Shuttle(Direction::Backward) => tr!("video-editor.command.shuttle_backward"),
        Command::Step(frames) if frames < 0 => tr!("video-editor.command.step_back"),
        Command::Step(_) => tr!("video-editor.command.step_forward"),
        Command::PreviousEdit => tr!("video-editor.command.previous_edit"),
        Command::NextEdit => tr!("video-editor.command.next_edit"),
        Command::GoToStart => tr!("video-editor.command.go_to_start"),
        Command::GoToEnd => tr!("video-editor.command.go_to_end"),
        Command::MarkIn => tr!("video-editor.command.mark_in"),
        Command::MarkOut => tr!("video-editor.command.mark_out"),
        Command::ClearMarks => tr!("video-editor.command.clear_marks"),
        Command::GoToIn => tr!("video-editor.command.go_to_in"),
        Command::GoToOut => tr!("video-editor.command.go_to_out"),
        Command::ZoomIn => tr!("video-editor.command.zoom_in"),
        Command::ZoomOut => tr!("video-editor.command.zoom_out"),
        Command::ZoomToFit => tr!("video-editor.command.zoom_to_fit"),
        Command::Arm(tool) => tool_name(tool),
        Command::Add(tool) => tool_name(tool),
        Command::AddRange => tr!("video-editor.command.add_range"),
        Command::AddWhole => tr!("video-editor.command.add_whole"),
        Command::AddCamera => tr!("video-editor.camera.add"),
        Command::AddEffect(kind) => kind.name(),
        Command::PreviousKey => tr!("video-editor.command.previous_key"),
        Command::NextKey => tr!("video-editor.command.next_key"),
        Command::KeyLanes => tr!("video-editor.keys.lanes"),
        Command::GraphEditor => tr!("video-editor.keys.graph"),
        Command::Interpolate(interpolation) => self::interpolation(interpolation),
        Command::Quality(selected) => quality(selected),
        Command::Thumbnails(mode) => thumbnails(mode),
        Command::Waveform(scale) => waveform(scale),
        Command::LayerHeight(height) => layer_height(height),
        Command::Trimmer(trimmer) => self::trimmer(trimmer),
        Command::RippleTrimTo(EditDirection::Previous) => {
            tr!("video-editor.command.ripple_trim_previous")
        }
        Command::RippleTrimTo(EditDirection::Next) => tr!("video-editor.command.ripple_trim_next"),
        Command::TrimTo(EditDirection::Previous) => tr!("video-editor.command.trim_previous"),
        Command::TrimTo(EditDirection::Next) => tr!("video-editor.command.trim_next"),
        Command::ExtendEdit => tr!("video-editor.command.extend_edit"),
        Command::AddMarker => tr!("video-editor.command.add_marker"),
        Command::AddClipMarker => tr!("video-editor.command.add_clip_marker"),
        Command::PreviousMarker => tr!("video-editor.command.previous_marker"),
        Command::NextMarker => tr!("video-editor.command.next_marker"),
        Command::EditMarker => tr!("video-editor.command.edit_marker"),
        Command::DeleteMarker => tr!("video-editor.command.delete_marker"),
        Command::ClearMarkers => tr!("video-editor.command.clear_markers"),
        Command::ProjectSettings => tr!("video-editor.command.project_settings"),
    }
}

pub(crate) fn change(change: &Change) -> Label {
    match change {
        Change::Edit(action) => self::action(*action),
        Change::Named(name) => Label::from(name.to_string()),
    }
}

pub(crate) fn action(action: Action) -> Label {
    match action {
        Action::Place => tr!("video-editor.action.place"),
        Action::Lay(Placing::Overwrite) => tr!("video-editor.action.overwrite"),
        Action::Lay(Placing::Insert) => tr!("video-editor.action.insert_edit"),
        Action::Insert => tr!("video-editor.action.insert"),
        Action::Redraw(Redraw::Move) => tr!("video-editor.action.redraw_move"),
        Action::Redraw(Redraw::Resize) => tr!("video-editor.action.redraw_resize"),
        Action::Redraw(Redraw::Rotate) => tr!("video-editor.action.redraw_rotate"),
        Action::Redraw(Redraw::Style) => tr!("video-editor.action.redraw_style"),
        Action::Redraw(Redraw::Text) => tr!("video-editor.action.redraw_text"),
        Action::Effects => tr!("video-editor.action.effects"),
        Action::Key => tr!("video-editor.action.key"),
        Action::AnimationPresets => tr!("video-editor.action.acts"),
        Action::Tween => tr!("video-editor.action.tween"),
        Action::Transitions => tr!("video-editor.action.transitions"),
        Action::Paste => tr!("video-editor.action.paste"),
        Action::Move => tr!("video-editor.action.move"),
        Action::Trim => tr!("video-editor.action.trim"),
        Action::Slip => tr!("video-editor.action.slip"),
        Action::RippleTrim => tr!("video-editor.action.ripple_trim"),
        Action::Roll => tr!("video-editor.action.roll"),
        Action::Slide => tr!("video-editor.action.slide"),
        Action::Extract => tr!("video-editor.action.extract"),
        Action::Split => tr!("video-editor.action.split"),
        Action::Delete => tr!("video-editor.action.delete"),
        Action::Cut => tr!("video-editor.action.cut"),
        Action::RippleDelete => tr!("video-editor.action.ripple_delete"),
        Action::Detach => tr!("video-editor.action.detach"),
        Action::Link => tr!("video-editor.action.link"),
        Action::Unlink => tr!("video-editor.action.unlink"),
        Action::Switch(Switch::Shown) => tr!("video-editor.action.layer_shown"),
        Action::Switch(Switch::Locked) => tr!("video-editor.action.layer_lock"),
        Action::Resize => tr!("video-editor.action.layer_height"),
        Action::Mark(Point::In) => tr!("video-editor.action.mark_in"),
        Action::Mark(Point::Out) => tr!("video-editor.action.mark_out"),
        Action::ClearMarks => tr!("video-editor.action.clear_marks"),
        Action::Marker => tr!("video-editor.action.marker"),
        Action::Reformat => tr!("video-editor.action.reformat"),
        Action::PasteAttributes => tr!("video-editor.action.paste_attributes"),
        Action::RemoveEffects => tr!("video-editor.action.remove_effects"),
        Action::Relink => tr!("video-editor.action.relink"),
    }
}

pub(crate) fn attribute(attribute: Attribute, from: &Piece) -> Label {
    match attribute {
        Attribute::Placement => tr!("video-editor.panel.drawing"),
        Attribute::Picture => tr!("video-editor.panel.picture"),
        Attribute::Speed => tr!("video-editor.panel.speed"),
        Attribute::AnimationPresets => tr!("video-editor.acts.group"),
        Attribute::Effect(slot) => from.effects().get(slot).map_or_else(
            || tr!("video-editor.panel.effects"),
            |slot| slot.effect.kind().name(),
        ),
        Attribute::Sound => tr!("video-editor.panel.sound"),
        Attribute::Camera => tr!("video-editor.camera.group"),
    }
}

pub(crate) fn key_fit(keys: KeyFit) -> Label {
    match keys {
        KeyFit::Maintain => tr!("video-editor.attributes.maintain"),
        KeyFit::Stretch => tr!("video-editor.attributes.stretch"),
    }
}

fn mismatch(mismatch: Mismatch) -> Label {
    match mismatch {
        Mismatch::MissingPicture => tr!("video-editor.relink.missing_picture"),
        Mismatch::UnexpectedPicture => tr!("video-editor.relink.unexpected_picture"),
        Mismatch::MissingSound => tr!("video-editor.relink.missing_sound"),
        Mismatch::TooShort { needed, frames } => {
            tr!(
                "video-editor.relink.too_short",
                needed = needed,
                frames = frames
            )
        }
    }
}

pub(crate) fn relink_refusal(refusal: &Refusal) -> Label {
    match refusal {
        Refusal::Probe(error) => Label::from(probe_reason(error)),
        Refusal::Unfit(Error::Mismatch { reason, .. }) => mismatch(*reason),
        Refusal::Unfit(error) => refused(error),
        Refusal::Unlike => tr!("video-editor.relink.unlike"),
    }
}

pub(crate) fn searched(found: usize, unreadable: usize) -> Label {
    let found = match found {
        0 => tr!("video-editor.relink.none_found"),
        count => tr!("video-editor.relink.searched", count = count),
    };
    match unreadable {
        0 => found,
        count => tr!(
            "video-editor.relink.unreadable",
            found = &found.to_string(),
            count = count
        ),
    }
}

pub(crate) fn refused(error: &Error) -> Label {
    match error {
        Error::Locked => tr!("video-editor.refused.locked"),
        Error::OutOfReach => tr!("video-editor.refused.out_of_reach"),
        Error::TooShort(path) => tr!(
            "video-editor.refused.too_short",
            name = &rikka_format::display_file_name(path)
        ),
        Error::NothingToPaste => tr!("video-editor.refused.nothing_to_paste"),
        Error::NoEffects => tr!("video-editor.refused.no_effects"),
        Error::Mismatch { path, reason } => tr!(
            "video-editor.refused.mismatch",
            name = &rikka_format::display_file_name(path),
            reason = &mismatch(*reason).to_string()
        ),
        other => tr!("video-editor.refused.other", reason = &other.to_string()),
    }
}

fn probe_reason(error: &ProbeError) -> String {
    match error {
        ProbeError::StillImage => tr!("video-editor.import.still").to_string(),
        ProbeError::Unsupported => tr!("video-editor.import.unknown").to_string(),
        ProbeError::UnknownDuration => tr!("video-editor.import.endless").to_string(),
        ProbeError::UnknownFrameRate => tr!("video-editor.import.unpaced").to_string(),
        ProbeError::Video(error) => error.to_string(),
        ProbeError::Audio(error) => error.to_string(),
    }
}

pub(crate) fn unimported(path: &Path, error: &ProbeError, count: usize) -> Label {
    let reason = probe_reason(error);
    match count {
        1 => tr!(
            "video-editor.import.refused",
            name = &rikka_format::display_file_name(path),
            reason = &reason
        ),
        _ => tr!(
            "video-editor.import.refused_many",
            name = &rikka_format::display_file_name(path),
            reason = &reason,
            others = count - 1
        ),
    }
}

pub(crate) fn trimmer(trimmer: Trimmer) -> Label {
    match trimmer {
        Trimmer::Select => tr!("video-editor.trimmer.select"),
        Trimmer::Ripple => tr!("video-editor.trimmer.ripple"),
        Trimmer::Roll => tr!("video-editor.trimmer.roll"),
        Trimmer::Slip => tr!("video-editor.trimmer.slip"),
        Trimmer::Slide => tr!("video-editor.trimmer.slide"),
    }
}

pub(crate) fn tool_name(tool: Tool) -> Label {
    match tool {
        Tool::Select => tr!("video-editor.tool.select"),
        Tool::Anchor => tr!("video-editor.stage.anchor"),
        Tool::Text => tr!("video-editor.tool.text"),
        Tool::Shape(kind) => shape(kind),
        Tool::Line => tr!("video-editor.tool.line"),
        Tool::Arrow => tr!("video-editor.tool.arrow"),
        Tool::Range(_) => tr!("video-editor.tool.range"),
    }
}

pub(crate) fn shape(kind: ShapeKind) -> Label {
    match kind {
        ShapeKind::Rectangle => tr!("video-editor.shape.rectangle"),
        ShapeKind::RoundedRectangle => tr!("video-editor.shape.rounded_rectangle"),
        ShapeKind::Ellipse => tr!("video-editor.shape.ellipse"),
        ShapeKind::Triangle => tr!("video-editor.shape.triangle"),
        ShapeKind::Polygon => tr!("video-editor.shape.polygon"),
        ShapeKind::Star => tr!("video-editor.shape.star"),
    }
}

pub(crate) fn graphic(graphic: &Graphic) -> String {
    match &graphic.art {
        Art::Text { lettering, .. } => lettering
            .text
            .lines()
            .find(|line| !line.trim().is_empty())
            .map_or_else(|| tr!("video-editor.tool.text").to_string(), str::to_owned),
        Art::Shape {
            shape: shape_art, ..
        } => shape(shape_art.kind()).to_string(),
        Art::Line { arrow: true, .. } => tr!("video-editor.tool.arrow").to_string(),
        Art::Line { arrow: false, .. } => tr!("video-editor.tool.line").to_string(),
    }
}

pub(crate) fn camera() -> Label {
    tr!("video-editor.art.camera")
}

pub(crate) fn area(shape: Option<ShapeKind>) -> Label {
    match shape {
        Some(kind) => self::shape(kind),
        None => tr!("video-editor.area.whole"),
    }
}

pub(crate) fn region(region: &Region, effects: &[EffectSlot]) -> String {
    let names: Vec<String> = effects
        .iter()
        .filter(|slot| slot.enabled)
        .map(|slot| slot.effect.kind().name().to_string())
        .collect();
    match (names.is_empty(), region.is_whole()) {
        (false, _) => names.join(" · "),
        (true, true) => tr!("video-editor.command.add_whole").to_string(),
        (true, false) => tr!("video-editor.tool.range").to_string(),
    }
}

pub(crate) fn quality(quality: Quality) -> Label {
    match quality {
        Quality::Auto => tr!("video-editor.quality.auto"),
        Quality::Full => tr!("video-editor.quality.full"),
        Quality::Half => tr!("video-editor.quality.half"),
        Quality::Quarter => tr!("video-editor.quality.quarter"),
    }
}

fn thumbnails(mode: Mode) -> Label {
    match mode {
        Mode::Continuous => tr!("video-editor.timeline.thumbnails_continuous"),
        Mode::Head => tr!("video-editor.timeline.thumbnails_head"),
        Mode::HeadAndTail => tr!("video-editor.timeline.thumbnails_ends"),
        Mode::Off => tr!("video-editor.timeline.thumbnails_off"),
    }
}

fn waveform(scale: Scale) -> Label {
    match scale {
        Scale::Logarithmic => tr!("video-editor.timeline.waveform_logarithmic"),
        Scale::Linear => tr!("video-editor.timeline.waveform_linear"),
    }
}

fn layer_height(height: Height) -> Label {
    match height {
        Height::SMALL => tr!("video-editor.timeline.height_small"),
        Height::MEDIUM => tr!("video-editor.timeline.height_medium"),
        Height::LARGE => tr!("video-editor.timeline.height_large"),
        other => tr!(
            "video-editor.timeline.height_px",
            px = &other.px().to_string()
        ),
    }
}

pub(crate) fn interpolation(interpolation: video_editor_project::Interpolation) -> Label {
    use video_editor_project::Interpolation;
    match interpolation {
        Interpolation::Linear => tr!("video-editor.keys.linear"),
        Interpolation::Bezier => tr!("video-editor.keys.bezier"),
        Interpolation::Continuous => tr!("video-editor.keys.continuous"),
        Interpolation::Auto => tr!("video-editor.keys.auto"),
        Interpolation::Hold => tr!("video-editor.keys.hold"),
        Interpolation::EasyEase => tr!("video-editor.keys.easy_ease"),
        Interpolation::EasyEaseIn => tr!("video-editor.keys.easy_ease_in"),
        Interpolation::EasyEaseOut => tr!("video-editor.keys.easy_ease_out"),
        Interpolation::Preset(easing) => tr!(
            "video-editor.keys.preset",
            curve = &family_label(easing.family).to_string(),
            ease = &ease_label(easing.ease).to_string()
        ),
    }
}

pub(crate) fn placement_field(field: video_editor_project::PlacementField) -> Label {
    use video_editor_project::PlacementField;
    match field {
        PlacementField::Position => tr!("video-editor.rows.position"),
        PlacementField::Depth => tr!("video-editor.rows.depth"),
        PlacementField::Anchor => tr!("video-editor.rows.anchor"),
        PlacementField::Zoom => tr!("video-editor.panel.zoom"),
        PlacementField::Aspect => tr!("video-editor.rows.aspect"),
        PlacementField::Rotation => tr!("video-editor.panel.rotation"),
        PlacementField::TiltX => tr!("video-editor.rows.tilt_x"),
        PlacementField::TiltY => tr!("video-editor.rows.tilt_y"),
        PlacementField::Opacity => tr!("video-editor.panel.opacity"),
    }
}

pub(crate) fn art_field(field: video_editor_project::ArtField, lined: bool) -> Label {
    use video_editor_project::ArtField;
    match field {
        ArtField::Width => tr!("video-editor.panel.width"),
        ArtField::Height => tr!("video-editor.panel.height"),
        ArtField::Corner => tr!("video-editor.panel.corner"),
        ArtField::Fill => tr!("video-editor.panel.fill_color"),
        ArtField::Stroke if lined => tr!("video-editor.panel.color"),
        ArtField::Stroke => tr!("video-editor.panel.outline_color"),
        ArtField::StrokeWidth if lined => tr!("video-editor.panel.line_width"),
        ArtField::StrokeWidth => tr!("video-editor.panel.outline_width"),
        ArtField::End => tr!("video-editor.rows.end"),
        ArtField::Size => tr!("video-editor.panel.size"),
        ArtField::Color => tr!("video-editor.panel.color"),
        ArtField::Spacing => tr!("video-editor.panel.letter_spacing"),
        ArtField::Reveal => tr!("video-editor.rows.reveal"),
    }
}

pub(crate) fn camera_field(field: video_editor_project::CameraField) -> Label {
    use video_editor_project::CameraField;
    match field {
        CameraField::Interest => tr!("video-editor.camera.interest"),
        CameraField::Dolly => tr!("video-editor.camera.dolly"),
        CameraField::Zoom => tr!("video-editor.camera.zoom"),
        CameraField::Roll => tr!("video-editor.camera.roll"),
        CameraField::Pan => tr!("video-editor.camera.pan"),
        CameraField::Tilt => tr!("video-editor.camera.tilt"),
        CameraField::Angle => tr!("video-editor.camera.angle"),
    }
}

pub(crate) fn fade_shape(shape: video_editor_project::FadeShape) -> Label {
    use video_editor_project::FadeShape;
    match shape {
        FadeShape::Linear => tr!("video-editor.fade.linear"),
        FadeShape::EqualPower => tr!("video-editor.fade.equal_power"),
        FadeShape::SCurve => tr!("video-editor.fade.s_curve"),
        FadeShape::Exponential => tr!("video-editor.fade.exponential"),
    }
}

pub(crate) fn mix_field(field: video_editor_project::MixField) -> Label {
    use video_editor_project::MixField;
    match field {
        MixField::Volume => tr!("video-editor.panel.volume"),
        MixField::Pan => tr!("video-editor.panel.pan"),
    }
}

pub(crate) fn property(
    property: &video_editor_project::Property,
    clip: &video_editor_project::Clip,
) -> Label {
    use video_editor_project::Property;
    let lined = clip
        .graphic()
        .is_some_and(|graphic| matches!(graphic.art, Art::Line { .. }));
    match property {
        Property::Placement(field) => placement_field(*field),
        Property::Art(field) => art_field(*field, lined),
        Property::Camera(field) => camera_field(*field),
        Property::Mix(field) => mix_field(*field),
        Property::Effect { slot, knob } => {
            let Some(effect_slot) = clip.effects().get(*slot) else {
                return Label::from(knob.clone());
            };
            let label = effect_slot
                .effect
                .knobs()
                .iter()
                .find(|entry| entry.key == knob)
                .map_or_else(|| knob.clone(), |entry| (entry.label)().to_string());
            tr!(
                "video-editor.keys.knob",
                knob = &label,
                effect = &effect_slot.effect.kind().name().to_string()
            )
        }
    }
}

pub(crate) fn preset_slot(slot: PresetSlot) -> Label {
    match slot {
        PresetSlot::In => tr!("video-editor.acts.enter"),
        PresetSlot::Out => tr!("video-editor.acts.exit"),
        PresetSlot::Loop => tr!("video-editor.acts.repeat"),
    }
}

pub(crate) fn animation_preset_kind(kind: AnimationPresetKind) -> Label {
    match kind {
        AnimationPresetKind::Fade => tr!("video-editor.acts.fade"),
        AnimationPresetKind::Slide => tr!("video-editor.acts.slide"),
        AnimationPresetKind::Pop => tr!("video-editor.acts.pop"),
        AnimationPresetKind::Zoom => tr!("video-editor.acts.zoom"),
        AnimationPresetKind::Spin => tr!("video-editor.acts.spin"),
        AnimationPresetKind::Wipe => tr!("video-editor.acts.wipe"),
        AnimationPresetKind::Blur => tr!("video-editor.acts.blur"),
        AnimationPresetKind::Typewriter => tr!("video-editor.acts.typewriter"),
    }
}

pub(crate) fn cycle(cycle: LoopKind) -> Label {
    match cycle {
        LoopKind::Shake => tr!("video-editor.acts.shake"),
        LoopKind::Pulse => tr!("video-editor.acts.pulse"),
        LoopKind::Float => tr!("video-editor.acts.float"),
        LoopKind::Spin => tr!("video-editor.acts.turn"),
    }
}

pub(crate) fn order(order: Order) -> Label {
    match order {
        Order::Forward => tr!("video-editor.acts.forward"),
        Order::Backward => tr!("video-editor.acts.backward"),
        Order::Centre => tr!("video-editor.acts.centre"),
        Order::Random(_) => tr!("video-editor.acts.random"),
    }
}

pub(crate) fn smooth(smooth: Smooth) -> Label {
    match smooth {
        Smooth::Manual => tr!("video-editor.easing.manual"),
        Smooth::Continuous => tr!("video-editor.easing.continuous"),
        Smooth::Auto => tr!("video-editor.easing.auto"),
    }
}

pub(crate) fn transition_family(family: TransitionFamily) -> Label {
    match family {
        TransitionFamily::Dissolve => tr!("video-editor.transition.dissolve"),
        TransitionFamily::Wipe => tr!("video-editor.transition.wipe"),
        TransitionFamily::Motion => tr!("video-editor.transition.motion"),
        TransitionFamily::Camera => tr!("video-editor.transition.camera"),
        TransitionFamily::Stylize => tr!("video-editor.transition.stylize"),
    }
}

pub(crate) fn transition_kind(kind: TransitionKind) -> Label {
    match kind {
        TransitionKind::CrossDissolve => tr!("video-editor.transition.cross_dissolve"),
        TransitionKind::FilmDissolve => tr!("video-editor.transition.film_dissolve"),
        TransitionKind::AdditiveDissolve => tr!("video-editor.transition.additive_dissolve"),
        TransitionKind::Dip => tr!("video-editor.transition.dip"),
        TransitionKind::BlurDissolve => tr!("video-editor.transition.blur_dissolve"),
        TransitionKind::NoiseDissolve => tr!("video-editor.transition.noise_dissolve"),
        TransitionKind::Wipe => tr!("video-editor.transition.wipe_kind"),
        TransitionKind::Split => tr!("video-editor.transition.split"),
        TransitionKind::IrisRound => tr!("video-editor.transition.iris_round"),
        TransitionKind::IrisBox => tr!("video-editor.transition.iris_box"),
        TransitionKind::Push => tr!("video-editor.transition.push"),
        TransitionKind::SlideIn => tr!("video-editor.transition.slide_in"),
        TransitionKind::SlideOut => tr!("video-editor.transition.slide_out"),
        TransitionKind::CrossZoom => tr!("video-editor.transition.cross_zoom"),
        TransitionKind::Turn => tr!("video-editor.transition.turn"),
        TransitionKind::ZoomIn => tr!("video-editor.transition.zoom_in"),
        TransitionKind::ZoomOut => tr!("video-editor.transition.zoom_out"),
        TransitionKind::Spin => tr!("video-editor.transition.spin"),
        TransitionKind::WhipPan => tr!("video-editor.transition.whip_pan"),
        TransitionKind::Stretch => tr!("video-editor.transition.stretch"),
        TransitionKind::Shake => tr!("video-editor.transition.shake"),
        TransitionKind::Glitch => tr!("video-editor.transition.glitch"),
        TransitionKind::ChromaSplit => tr!("video-editor.transition.chroma_split"),
        TransitionKind::Flash => tr!("video-editor.transition.flash"),
        TransitionKind::LightLeak => tr!("video-editor.transition.light_leak"),
        TransitionKind::FilmBurn => tr!("video-editor.transition.film_burn"),
        TransitionKind::Pixelate => tr!("video-editor.transition.pixelate"),
        TransitionKind::LensWarp => tr!("video-editor.transition.lens_warp"),
        TransitionKind::LiquidWarp => tr!("video-editor.transition.liquid_warp"),
    }
}

pub(crate) fn transition_knob(kind: TransitionKind, knob: TransitionKnob) -> Label {
    match (knob, kind) {
        (TransitionKnob::Softness, _) => tr!("video-editor.transition.softness"),
        (TransitionKnob::Blur, _) => tr!("video-editor.transition.blur"),
        (TransitionKnob::Size, _) => tr!("video-editor.transition.size"),
        (TransitionKnob::Shutter, _) => tr!("video-editor.transition.shutter"),
        (TransitionKnob::Tint, _) => tr!("video-editor.transition.tint"),
        (TransitionKnob::Amount, TransitionKind::ZoomIn | TransitionKind::ZoomOut) => {
            tr!("video-editor.transition.zoom")
        }
        (TransitionKnob::Amount, TransitionKind::Spin) => tr!("video-editor.transition.turns"),
        (TransitionKnob::Amount, TransitionKind::Stretch) => {
            tr!("video-editor.transition.stretching")
        }
        (TransitionKnob::Amount, TransitionKind::Shake) => tr!("video-editor.transition.swing"),
        (TransitionKnob::Amount, TransitionKind::ChromaSplit) => {
            tr!("video-editor.transition.split_apart")
        }
        (TransitionKnob::Amount, TransitionKind::Pixelate) => tr!("video-editor.transition.cell"),
        (TransitionKnob::Amount, TransitionKind::LensWarp | TransitionKind::LiquidWarp) => {
            tr!("video-editor.transition.warp")
        }
        (TransitionKnob::Amount, TransitionKind::Flash) => {
            tr!("video-editor.transition.brightness")
        }
        (TransitionKnob::Amount, _) => tr!("video-editor.transition.amount"),
    }
}

pub(crate) fn alignment_at_cut(at: TransitionAlignment) -> Label {
    match at {
        TransitionAlignment::End => tr!("video-editor.transition.end"),
        TransitionAlignment::Centre => tr!("video-editor.transition.centre"),
        TransitionAlignment::Start => tr!("video-editor.transition.start"),
    }
}
