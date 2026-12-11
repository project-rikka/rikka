mod builtin;
mod file;
mod motion;
mod parenting;

use animator_prop::{PropKey, PropSetting};
use rikka_mmd::VmdCurve;

fn key(setting: PropSetting, frame: u32, value: f32) -> PropKey {
    PropKey {
        setting,
        frame,
        value,
        curve: VmdCurve::LINEAR,
    }
}
