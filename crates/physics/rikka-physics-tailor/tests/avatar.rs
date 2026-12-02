use std::sync::OnceLock;

use rikka_model_core::Model;
use rikka_physics_tailor::ClothAsset;

use crate::support::{build_asset, read};

const AVATAR: &[u8] = include_bytes!("../../../model/rikka-vrm/assets/avatar.vrm");

pub(crate) fn avatar() -> &'static Model {
    static MODEL: OnceLock<Model> = OnceLock::new();
    MODEL.get_or_init(|| read(AVATAR, "avatar.vrm"))
}

pub(crate) fn avatar_asset() -> &'static ClothAsset {
    static ASSET: OnceLock<ClothAsset> = OnceLock::new();
    ASSET.get_or_init(|| build_asset(avatar()))
}
