fn main() -> Result<(), Box<dyn std::error::Error>> {
    rikka_shader_build::Package::from_environment()?
        .precise_floating_point()
        .build()?;
    Ok(())
}
