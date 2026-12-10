use animator_cast::{BoneTool, FigureId, PropRole};
use animator_inspector::Studio;
use rikka_input::Chord;

use crate::controls::MmdControls;
use crate::vocabulary::{
    KeyRange, Lamp, Placement, Placing, SelfShadow, Shortcut, Stand, Tracking, Viewpoint,
};

pub trait FrameWork {
    fn mmd(&self) -> &MmdControls;
    fn mmd_mut(&mut self) -> &mut MmdControls;
    fn heading(&self) -> String;
    fn shortcut(&self, shortcut: Shortcut) -> Option<Chord>;
    fn camera_subjects(&self) -> Vec<String>;
    fn camera_subject(&self) -> Option<usize>;
    fn choose_camera_subject(&mut self, index: usize);
    fn go_to(&mut self, frame: u32);
    fn step(&mut self, frames: i64);
    fn go_to_key(&mut self, forward: bool);
    fn go_to_edge(&mut self, end: bool);
    fn can_undo(&self) -> bool;
    fn can_redo(&self) -> bool;
    fn undo(&mut self);
    fn redo(&mut self);
    fn show_now(&mut self);
    fn pick_column(&mut self);
    fn has_picks(&self) -> bool;
    fn can_paste_keys(&self) -> bool;
    fn copy_keys(&mut self);
    fn paste_keys(&mut self, mirrored: bool);
    fn delete_keys(&mut self);
    fn pick_range(&mut self, range: KeyRange, from: u32, to: u32);
    fn open_scaling(&mut self);
}

pub trait CurveWork {
    fn copy_curve(&mut self);
    fn has_copied_curve(&self) -> bool;
    fn paste_curve(&mut self);
    fn flatten_curve(&mut self);
}

pub trait BoneWork {
    fn set_tool(&mut self, tool: BoneTool);
    fn pick_all_bones(&mut self);
    fn pick_unregistered_bones(&mut self);
    fn copy_pose(&mut self);
    fn can_paste_pose(&self) -> bool;
    fn paste_pose(&mut self, mirrored: bool);
    fn can_register(&self) -> bool;
    fn has_unregistered(&self) -> bool;
    fn register(&mut self);
    fn reset_bones(&mut self);
}

pub trait ModelWork {
    fn stand(&self) -> Stand;
    fn chosen_figure_id(&self) -> Option<FigureId>;
    fn choose_figure(&mut self, figure: Option<FigureId>);
    fn add_model(&mut self);
    fn delete_figure(&mut self);
    fn figure_visible(&self) -> Option<bool>;
    fn set_figure_visible(&mut self, visible: bool);
    fn iks(&self) -> Vec<String>;
    fn ik_enabled(&self, ik: &str) -> bool;
    fn set_ik(&mut self, ik: &str, on: bool);
    fn register_switches(&mut self);
    fn open_outside_parents(&mut self);
}

pub trait FacialWork {
    fn morph_weight(&self, morph: &str) -> f32;
    fn register_morph(&mut self, morph: &str);
}

pub trait CameraWork {
    fn fov(&self) -> f32;
    fn set_fov(&mut self, degrees: f32);
    fn perspective(&self) -> bool;
    fn set_perspective(&mut self, on: bool);
    fn register_camera(&mut self);
    fn reset_camera(&mut self);
}

pub trait LightWork {
    fn lamp(&self) -> Lamp;
    fn set_lamp(&mut self, lamp: Lamp);
    fn register_lamp(&mut self);
    fn reset_lamp(&mut self);
}

pub trait ShadowWork {
    fn self_shadow(&self) -> SelfShadow;
    fn set_self_shadow(&mut self, shadow: SelfShadow);
    fn register_self_shadow(&mut self);
}

pub trait AccessoryWork {
    fn accessories(&self) -> Vec<(PropRole, String)>;
    fn chosen_accessory(&self) -> Option<PropRole>;
    fn choose_accessory(&mut self, role: PropRole);
    fn add_accessory(&mut self);
    fn delete_accessory(&mut self);
    fn placement(&self, role: PropRole) -> Option<Placement>;
    fn set_placing(&mut self, role: PropRole, placing: Placing, value: f32);
    fn accessory_visible(&self, role: PropRole) -> bool;
    fn set_accessory_visible(&mut self, role: PropRole, visible: bool);
    fn register_accessory(&mut self);
}

pub trait ViewWork {
    fn view_from(&mut self, viewpoint: Viewpoint);
    fn track(&mut self, tracking: Option<Tracking>);
}

pub trait PlayWork {
    fn play_pause(&mut self);
    fn toggle_repeat(&mut self);
    fn play_span(&self) -> (Option<u32>, Option<u32>);
    fn set_play_start(&mut self, frame: Option<u32>);
    fn set_play_stop(&mut self, frame: Option<u32>);
    fn set_volume(&mut self, volume: f32);
}

pub trait Console:
    Studio
    + FrameWork
    + CurveWork
    + BoneWork
    + ModelWork
    + FacialWork
    + CameraWork
    + LightWork
    + ShadowWork
    + AccessoryWork
    + ViewWork
    + PlayWork
{
}

impl<T> Console for T where
    T: Studio
        + FrameWork
        + CurveWork
        + BoneWork
        + ModelWork
        + FacialWork
        + CameraWork
        + LightWork
        + ShadowWork
        + AccessoryWork
        + ViewWork
        + PlayWork
{
}

pub type Desk<'a> = animator_ui::Desk<'a, dyn Console>;

pub type Reach = animator_ui::Reach<dyn Console>;
