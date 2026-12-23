use std::fmt::Write as _;
use std::path::PathBuf;

const THEMES: &str = "themes";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo::rerun-if-changed={THEMES}");
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    let mut themes = std::fs::read_dir(THEMES)?
        .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
        .collect::<Result<Vec<String>, std::io::Error>>()?;
    themes.sort();
    let mut listing = String::from("static BUILTIN_SOURCES: &[(&str, &str)] = &[\n");
    for theme in &themes {
        let stem = theme.strip_suffix(".toml").ok_or("a theme is not TOML")?;
        let path = root.join(THEMES).join(theme);
        writeln!(listing, "    ({stem:?}, include_str!({path:?})),")?;
    }
    listing.push_str("];\n");
    std::fs::write(
        PathBuf::from(std::env::var("OUT_DIR")?).join("builtin_sources.rs"),
        listing,
    )?;
    Ok(())
}
