fn main() -> Result<(), Box<dyn std::error::Error>> {
    rikka_shader_build::Package::from_environment()?
        .vulkan_memory_model()
        .build()?;
    Ok(())
}
