use std::sync::Arc;

use animator_cast::{Prop, PropId, PropRole};
use animator_motion::Cut;
use animator_prop::{Board, Holder, PropSetting};
use rikka_app::prelude::TextDocument;

pub trait PropEditing {
    fn prop_of(&self, role: PropRole) -> Option<Arc<Prop>>;
    fn item_naming(&self) -> &TextDocument;
    fn rename_item(&mut self, role: PropRole);
    fn prop_value(&self, role: PropRole, prop: &Prop, setting: PropSetting) -> f32;
    fn apply_prop(&mut self, role: PropRole, setting: PropSetting, value: f32);
    fn key_prop(&mut self, role: PropRole, setting: PropSetting);
    fn clear_prop(&mut self, role: PropRole, settings: &[PropSetting]);
    fn attach_prop(&mut self, role: PropRole, anchor: Option<Holder>);
    fn key_anchor(&mut self, role: PropRole);
    fn clear_anchor(&mut self, role: PropRole);
    fn resize_board(&mut self, role: PropRole, board: Board);
    fn looking_through(&self) -> Option<PropId>;
    fn look_through(&mut self, camera: Option<PropId>);
}

pub trait CutEditing {
    fn cut_now(&self) -> Cut;
    fn cut_to(&mut self, cut: Cut);
    fn key_cut(&mut self);
    fn clear_cuts(&mut self);
}
