use std::error::Error;
use std::fmt::Write as _;
use std::path::PathBuf;

use rikka_shader_build::{in_shards, module_sources};
use rikka_shader_graph::Library;
use rikka_shader_presets::presets;
use rikka_shader_programs::{
    Compilers, compile_template, source, template_declaration, write_template,
};

type Failure = Box<dyn Error + Send + Sync>;

const MODULES: &str = "../rikka-renderer-3d/shaders/lib";

fn main() -> Result<(), Failure> {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    let out = PathBuf::from(std::env::var("OUT_DIR")?);
    println!("cargo::rerun-if-changed={MODULES}");

    let modules = module_sources(&root.join(MODULES))?;
    in_shards(
        presets(),
        || Ok::<_, Failure>(Compilers::new(&modules)?),
        |compilers, preset| {
            let key = preset.key;
            let library = Library::standard();
            let material = preset
                .graph(&library)
                .and_then(|graph| graph.material(&library, key))
                .map_err(|error| format!("{key}: {error}"))?;
            let compiled = compile_template(
                &compilers.optimized,
                Some(&compilers.draft),
                key,
                &source(&material.source),
            )
            .map_err(|error| format!("{key}: {error}\n{}", material.source))?;
            let output = out.join("presets").join(key);
            std::fs::create_dir_all(&output)?;
            Ok(write_template(&output, compiled)?)
        },
    )?;

    let mut listing = String::from(
        "pub static PRESETS: &[(&str, rikka_shader_programs::TemplateArtifact)] = &[\n",
    );
    for preset in presets() {
        let key = preset.key;
        let folder = format!("presets/{key}");
        writeln!(
            listing,
            "    ({key:?}, {}),",
            template_declaration(&out.join(&folder), &folder)?
        )?;
    }
    listing.push_str("];\n");
    std::fs::write(out.join("presets.rs"), listing)?;
    Ok(())
}
