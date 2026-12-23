fn main() -> Result<(), Box<dyn std::error::Error>> {
    rikka_shader_build::Package::from_environment()?
        .imports("../../../graphics/rikka-renderer/shaders")
        .vulkan_memory_model()
        .build()?;
    Ok(())
}
