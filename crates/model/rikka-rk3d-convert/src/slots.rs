use rikka_model_core::{LayerChannels, MaterialTextures, TextureChannel, TextureId};
use rikka_rk3d::TextureSlot;

pub(crate) fn texture_slot(
    textures: &mut MaterialTextures,
    slot: TextureSlot,
) -> &mut Option<TextureId> {
    match slot {
        TextureSlot::Anisotropy => &mut textures.anisotropy,
        TextureSlot::BaseColor => &mut textures.base_color,
        TextureSlot::Coat => &mut textures.coat,
        TextureSlot::CoatNormal => &mut textures.coat_normal,
        TextureSlot::CoatRoughness => &mut textures.coat_roughness,
        TextureSlot::Detail => &mut textures.detail,
        TextureSlot::Emissive => &mut textures.emissive,
        TextureSlot::Iridescence => &mut textures.iridescence,
        TextureSlot::IridescenceThickness => &mut textures.iridescence_thickness,
        TextureSlot::Matcap => &mut textures.matcap,
        TextureSlot::MetallicRoughness => &mut textures.metallic_roughness,
        TextureSlot::Normal => &mut textures.normal,
        TextureSlot::Occlusion => &mut textures.occlusion,
        TextureSlot::OutlineWidth => &mut textures.outline_width,
        TextureSlot::Rim => &mut textures.rim,
        TextureSlot::Shade => &mut textures.shade,
        TextureSlot::ShadingRamp => &mut textures.shading_ramp,
        TextureSlot::ShadingShift => &mut textures.shading_shift,
        TextureSlot::SheenColor => &mut textures.sheen_color,
        TextureSlot::SheenRoughness => &mut textures.sheen_roughness,
        TextureSlot::Specular => &mut textures.specular,
        TextureSlot::SpecularColor => &mut textures.specular_color,
        TextureSlot::Thickness => &mut textures.thickness,
        TextureSlot::Transmission => &mut textures.transmission,
        TextureSlot::UvAnimationMask => &mut textures.uv_animation_mask,
    }
}

pub(crate) fn channel_slot(
    channels: &mut LayerChannels,
    slot: TextureSlot,
) -> Option<&mut TextureChannel> {
    Some(match slot {
        TextureSlot::Specular => &mut channels.specular,
        TextureSlot::Coat => &mut channels.coat,
        TextureSlot::CoatRoughness => &mut channels.coat_roughness,
        TextureSlot::SheenRoughness => &mut channels.sheen_roughness,
        TextureSlot::Transmission => &mut channels.transmission,
        TextureSlot::Thickness => &mut channels.thickness,
        TextureSlot::Iridescence => &mut channels.iridescence,
        TextureSlot::IridescenceThickness => &mut channels.iridescence_thickness,
        _ => return None,
    })
}
