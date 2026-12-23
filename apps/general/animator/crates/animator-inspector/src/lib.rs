mod card;
mod cards;
mod controls;
mod garment_editing;
mod inspector;
mod listed;
mod outside_editing;
mod prop_editing;
mod refining;
mod refining_popup;
mod screen_editing;
mod studio;
mod traits;
mod wardrobe_editing;
mod wording;

pub use card::{Card, FaceTab};
pub use cards::{CORNER as CARDS_CORNER, cards};
pub use controls::{Controls, Dial, HoldChange, HoldDial, Pane};
pub use garment_editing::{GarmentEditing, TakeOff};
pub use inspector::{inspector, outside_parents};
pub use listed::Listed;
pub use outside_editing::{OutsideDraft, OutsideEditing};
pub use prop_editing::{CutEditing, PropEditing};
pub use refining::{Findings, RefineEditing, Refining};
pub use refining_popup::refining_popup;
pub use screen_editing::{
    ScreenChange, ScreenEditing, ScreenRow, SurfacePicking, SurfaceSuggestion,
};
pub use studio::{Desk, Reach, SettingEditing, Studio, StudioCore};
pub use traits::{
    CardFocus, ClothEditing, CurveEditing, EmitterNaming, EmitterShaping, HoldEditing,
    LiquidSettings, MorphEditing, PoseEditing, PourTiming,
};
pub use wardrobe_editing::WardrobeEditing;

pub static CATALOGS: &[(&str, &str)] = rikka_i18n::catalogs!();
