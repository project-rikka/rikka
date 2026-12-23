mod curve_editor;
mod desk;
mod drawing;
mod labels;
mod rows;
mod screen;

pub use curve_editor::CurveEditor;
pub use desk::{Desk, Reach};
pub use drawing::{
    LEFT_HAND_TINT, PIN_TINT, RIGHT_HAND_TINT, centred, disc, dotted, stroke, track_tint,
};
pub use labels::{
    anchor_label, cut_label, degrees, emitter_setting_label, error_chain, finger_label,
    follow_label, frame_clock, handle_label, holding_hand_label, joint_axis_label, outfit_label,
    outside_parent_label, part_label, prop_setting_label, root_label, side_label, sided_label,
    slot_label, sound_setting_label, wind_setting_label,
};
pub use rows::{
    LABEL_WIDTH, choice, fold, folding, foldout, framed, glyph, glyph_menu, heading, key_controls,
    labelled, toggle,
};
pub use screen::{ScreenPick, screen_fit_label, screen_picks, screen_source_label};

pub static CATALOGS: &[(&str, &str)] = rikka_i18n::catalogs!();
