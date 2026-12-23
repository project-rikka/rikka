fn main() -> Result<(), std::env::VarError> {
    println!("cargo::rerun-if-changed=build.rs");
    let icons = std::env::var("RIKKA_ICON_FONTS")?;
    let runtime = std::env::var("RIKKA_WINDOWS_RUNTIME")?;
    println!("cargo::rustc-env=RIKKA_EMBEDDED_ICON_FONTS={icons}");
    println!("cargo::rustc-env=RIKKA_EMBEDDED_UI_FONTS={runtime}/share/rikka/fonts");
    Ok(())
}
