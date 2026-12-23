fn main() -> Result<(), Box<dyn std::error::Error>> {
    rikka_shader_build::Package::from_environment()?
        .imports("../../rikka-physics-gpu/shaders")
        .precise_floating_point()
        .vulkan_memory_model()
        .build()?;
    Ok(())
}
