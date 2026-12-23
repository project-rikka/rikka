use rikka_model::Model;

pub(crate) fn material_class(model: &Model, material: u32) -> Option<&'static str> {
    let surface = model.materials.get(material as usize)?.surface()?;
    Some(rikka_model_gpu::class_preset(surface).preset())
}
