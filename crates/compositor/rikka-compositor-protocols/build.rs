use std::path::PathBuf;

const PROTOCOLS: &str = "../../foundation/rikka-wayland-protocols/xml";
const RUNTIME: &str = "rikka_wayland_wire";
const SHARED: &str = "rikka_wayland_protocols";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo::rerun-if-changed={PROTOCOLS}");
    let protocols = rikka_wayland_scanner::protocols(PROTOCOLS.as_ref())?;
    let generated = rikka_wayland_scanner::server(&protocols, RUNTIME, SHARED)?;
    let out = PathBuf::from(std::env::var("OUT_DIR")?);
    std::fs::write(out.join("protocols.rs"), generated)?;
    Ok(())
}
