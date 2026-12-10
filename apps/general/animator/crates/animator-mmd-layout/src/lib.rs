mod accessory;
mod bone;
mod camera;
mod chrome;
mod console;
mod controls;
mod curve;
mod facial;
mod frame;
mod light;
mod model;
mod play;
mod shadow;
mod strip;
mod view;
mod vocabulary;
mod wording;

pub use console::{
    AccessoryWork, BoneWork, CameraWork, Console, CurveWork, Desk, FacialWork, FrameWork,
    LightWork, ModelWork, PlayWork, Reach, ShadowWork, ViewWork,
};
pub use controls::MmdControls;
pub use frame::{frame_footer, frame_header};
pub use strip::{STRIP_HEIGHT, strip};
pub use vocabulary::{
    FOV_DEGREES, KeyRange, Lamp, PANELS, Placement, Placing, Section, SelfShadow, ShadowMode,
    Shortcut, Stand, Tracking, Viewpoint,
};

pub static CATALOGS: &[(&str, &str)] = rikka_i18n::catalogs!();
