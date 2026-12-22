use crate::Card;
use crate::Dial;
use crate::HoldChange;
use crate::HoldDial;
use crate::Listed;
use crate::Pane;
use animator_body::Body;
use animator_body::Faces;
use animator_body::HandPreset;
use animator_body::HumanPose;
use animator_body::MorphWeights;
use animator_body::Side;
use animator_cast::Figure;
use animator_cast::FigureId;
use animator_cast::Garment;
use animator_cast::Grip;
use animator_cast::Tuning;
use animator_cloth::Field;
use animator_cloth::Knob;
use animator_cloth::PhysicsMode;
use animator_cloth::Reading;
use animator_edit::Channel;
use animator_fluid::Aim;
use animator_fluid::Anchor;
use animator_fluid::Emitter;
use animator_fluid::EmitterSetting;
use animator_fluid::EmitterValue;
use animator_fluid::FluidSettings;
use animator_fluid::Property;
use animator_fluid::Shape;
use animator_hold::HoldId;
use animator_motion::Automation;
use animator_motion::GazeMode;
use animator_motion::Part;
use animator_motion::PoseSample;
use animator_motion::Tag;
use animator_solve::EyeDirection;
use animator_solve::Handle;
use animator_solve::JointAxis;
use rikka_app::prelude::TextDocument;
use rikka_model::mmd::VmdCurve;
use rikka_physics_tailor::AnalyzedPiece;
use rikka_physics_tailor::ClothTuning;
use rikka_physics_tailor::PieceKey;
use rikka_physics_tailor::Quality;
use std::sync::Arc;

pub trait LiquidSettings {
    fn draft_fluid_settings(&mut self, settings: FluidSettings);
    fn fluid_settings(&self) -> FluidSettings;
    fn set_fluid_settings(&mut self, settings: FluidSettings);
}

pub trait ClothEditing {
    fn can_save_cloth(&self) -> bool;
    fn choose_piece(&mut self, key: PieceKey);
    fn chosen_figure(&self) -> Option<&Figure>;
    fn chosen_piece(&self) -> Option<&AnalyzedPiece>;
    fn cloth_draft(&self, dial: Dial) -> Option<f32>;
    fn cloth_quality(&self) -> Quality;
    fn draft_cloth(&mut self, dial: Dial, value: f32);
    fn figure_tuning(&self) -> Option<ClothTuning>;
    fn garment(&self, piece: &AnalyzedPiece) -> Option<Garment>;
    fn redetect(&mut self);
    fn reset_figure_tuning(&mut self);
    fn reset_piece(&mut self, key: PieceKey);
    fn save_cloth(&mut self);
    fn set_cloth_quality(&mut self, quality: Quality);
    fn set_physics_mode(&mut self, mode: PhysicsMode);
    fn set_bone_gravity(&mut self, gravity: f32);
    fn set_field(&mut self, key: PieceKey, field: Field, reading: Reading);
    fn set_figure_knob(&mut self, knob: Knob, value: f32);
    fn set_knob(&mut self, key: PieceKey, knob: Knob, value: f32);
    fn set_layer(&mut self, key: PieceKey, layer: Option<u8>);
    fn set_piece_enabled(&mut self, key: PieceKey, enabled: bool);
    fn set_preset(&mut self, key: PieceKey, preset: rikka_physics_tailor::Preset);
    fn show_painting(&mut self, open: bool);
    fn show_pane(&mut self, pane: Pane);
}

pub trait CurveEditing {
    fn channel(&self) -> Channel;
    fn channels(&self) -> &'static [Channel];
    fn choose_channel(&mut self, index: usize);
    fn shown_curve(&self) -> VmdCurve;
    fn bend(&mut self, curve: VmdCurve);
}

pub trait CardFocus {
    fn aim_gaze(&mut self, mode: GazeMode);
    fn card(&self) -> Option<Card>;
    fn eye_direction(&mut self, eye: Option<Side>, eye_direction: EyeDirection);
    fn focus_joint(&mut self, joint: Option<Handle>);
    fn focused_joint(&self) -> Option<Handle>;
    fn open_card(&mut self, card: Option<Card>);
    fn shown_pose(&self, body: &Body, pose_sample: &PoseSample) -> HumanPose;
}

pub trait HoldEditing {
    fn apply_hold(&mut self, hold: HoldId, dial: HoldDial, value: f32);
    fn change_hold(&mut self, hold: HoldId, change: HoldChange);
    fn draft_hold(&mut self, hold: HoldId, dial: HoldDial, value: f32);
    fn drop_hold(&mut self, id: FigureId, hold: HoldId);
    fn hold_dial(&self, listed: &Listed, dial: HoldDial) -> f32;
    fn listed_holds(&self) -> Vec<Listed>;
    fn release_hold(&mut self, id: FigureId, hold: HoldId);
    fn subject_figure(&self) -> Option<FigureId>;
}

pub trait EmitterNaming {
    fn chosen_emitter(&self) -> Option<&Arc<Emitter>>;
    fn naming(&self) -> &TextDocument;
    fn rename_emitter(&mut self);
}

pub trait MorphEditing {
    fn apply_typed_morphs(&mut self);
    fn choose_morph(&mut self, morph: &str);
    fn chosen_faces(&self) -> Option<&Arc<Faces>>;
    fn chosen_morph(&self) -> Option<String>;
    fn current_morph_weights(&self) -> Option<MorphWeights>;
    fn drop_typed_morphs(&mut self);
    fn express(&mut self, change: &mut dyn FnMut(&Faces, &mut MorphWeights));
    fn morph_entry(&self) -> &TextDocument;
    fn morph_query(&self) -> &TextDocument;
    fn morphs_now(&self) -> Option<(MorphWeights, MorphWeights)>;
    fn morphs_open(&self) -> bool;
    fn revert_morphs(&mut self);
    fn set_morphs(&mut self, morphs: &[String], weight: f32);
    fn show_morphs(&mut self, open: bool);
    fn sides_open(&self, name: &str) -> bool;
    fn toggle_morph_keys(&mut self, morphs: &[String]);
    fn toggle_sides(&mut self, name: &str);
    fn type_morphs(&mut self, morphs: Vec<String>, weight: f32);
    fn typed_morphs(&self) -> Option<&[String]>;
    fn unregistered_morphs(&self) -> Vec<String>;
}

pub trait PoseEditing {
    fn apply_tuning(&mut self, tuning: Tuning, value: f32);
    fn automate(&mut self, change: &mut dyn FnMut(&mut Automation));
    fn automation(&self) -> Option<Automation>;
    fn hand_preset(&mut self, side: Side, preset: HandPreset);
    fn limits(&self) -> bool;
    fn mirror_joint(&mut self, joint: Handle);
    fn regrip(&mut self, side: Side, grip: Grip, value: f32);
    fn reset_joint(&mut self, joint: Handle);
    fn reset_style(&mut self);
    fn retag(&mut self, tag: Tag);
    fn sampled_now(&self) -> Option<PoseSample>;
    fn set_joint(&mut self, axis: JointAxis, angle: f32);
    fn shown_tag(&self) -> Tag;
    fn touch_with(&mut self, change: &mut dyn FnMut(&mut PoseSample));
    fn tuned(&self, tuning: Tuning) -> f32;
    fn unregistered_parts(&self) -> Vec<Part>;
}

pub trait EmitterShaping {
    fn anchor(&mut self, setting: EmitterSetting, anchor: Anchor);
    fn apply_blob(&mut self, size: f32);
    fn apply_property(&mut self, property: Property, value: EmitterValue);
    fn choose_aim(&mut self, aim: Aim);
    fn choose_preset(&mut self, preset: animator_fluid::Preset);
    fn choose_shape(&mut self, shape: Shape);
    fn choose_surface_figure(&mut self, figure: String);
    fn cover_material(&mut self, material: u32, covered: bool);
    fn draft_blob(&mut self, size: f32);
    fn draft_property(&mut self, property: Property, value: EmitterValue);
    fn mixed(&self, emitter: &Emitter, property: Property) -> EmitterValue;
    fn reset_property(&mut self, property: Property);
}

pub trait PourTiming {
    fn end_pour_here(&mut self);
    fn pour_for(&mut self, seconds: f32);
    fn pour_from(&mut self, start: u32);
    fn start_pour_here(&mut self);
}
