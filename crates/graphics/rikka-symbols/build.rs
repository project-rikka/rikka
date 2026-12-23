use std::path::PathBuf;

use rikka_symbols_scanner::{Kind, constants};

const FONTS: &str = "RIKKA_ICON_FONTS";
const LISTINGS: &str = "RIKKA_ICON_LISTINGS";

const TABLES: [(Kind, &str, &str, &str); 2] = [
    (
        Kind::Brands,
        "icons.json",
        "FontAwesomeBrands.otf",
        "brands.rs",
    ),
    (
        Kind::Material,
        "MaterialSymbolsRounded.codepoints",
        "MaterialSymbolsRounded.ttf",
        "material.rs",
    ),
];

fn folder(variable: &str) -> Result<PathBuf, String> {
    println!("cargo::rerun-if-env-changed={variable}");
    std::env::var_os(variable)
        .map(PathBuf::from)
        .ok_or_else(|| format!("{variable} does not name the icon fonts' files"))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo::rerun-if-changed=build.rs");
    let (fonts, listings, out) = (folder(FONTS)?, folder(LISTINGS)?, folder("OUT_DIR")?);
    for (kind, listing, font, table) in TABLES {
        std::fs::write(
            out.join(table),
            constants(kind, &listings.join(listing), &fonts.join(font))?,
        )?;
    }
    Ok(())
}
