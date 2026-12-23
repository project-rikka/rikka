use std::error::Error;
use std::fmt::Write as _;
use std::path::PathBuf;

use rikka_shader_build::{in_shards, modules};
use rikka_shader_graph::Library;
use rikka_shader_programs::{compile_template, source, template_declaration, write_template};
use rikka_slang::{Compiler, Optimization};

type Failure = Box<dyn Error + Send + Sync>;

const MODULES: &str = "../rikka-renderer-3d/shaders/lib";

const PRESETS: [&str; 30] = [
    "anime",
    "endfield_body",
    "endfield_face",
    "endfield_hair",
    "endfield_skin",
    "flat",
    "genshin_body",
    "genshin_face",
    "glow",
    "gooch",
    "halftone",
    "hatching",
    "hybrid",
    "mmd",
    "mtoon",
    "painterly",
    "pbr",
    "pbr_cloth",
    "pbr_eye",
    "pbr_glass",
    "pbr_hair",
    "pbr_skin",
    "sketch",
    "starrail_body",
    "starrail_face",
    "starrail_hair",
    "toon_basic",
    "zenless_body",
    "zenless_face",
    "zenless_hair",
];

fn main() -> Result<(), Failure> {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    let out = PathBuf::from(std::env::var("OUT_DIR")?);
    println!("cargo::rerun-if-changed={MODULES}");

    let modules = modules(&root.join(MODULES))?
        .into_iter()
        .map(|module| Ok((module.bundled.name, std::fs::read_to_string(module.path)?)))
        .collect::<Result<Vec<_>, Failure>>()?;
    let compiler = |optimization| {
        modules
            .iter()
            .fold(
                Compiler::builder().optimization(optimization),
                |builder, (name, text)| builder.module(name, text.clone()),
            )
            .build()
    };
    in_shards(
        &PRESETS,
        || Ok::<_, Failure>((compiler(Optimization::High)?, compiler(Optimization::None)?)),
        |(optimized, draft), key| {
            let preset =
                rikka_shader_presets::preset(key).ok_or_else(|| format!("no preset {key}"))?;
            let library = Library::standard();
            let material = preset
                .graph(&library)
                .and_then(|graph| graph.material(&library, key))
                .map_err(|error| format!("{key}: {error}"))?;
            let compiled = compile_template(optimized, Some(draft), key, &source(&material.source))
                .map_err(|error| format!("{key}: {error}\n{}", material.source))?;
            let output = out.join("presets").join(key);
            std::fs::create_dir_all(&output)?;
            Ok(write_template(&output, compiled)?)
        },
    )?;

    let mut listing = String::from(
        "pub static PRESETS: &[(&str, rikka_shader_programs::TemplateArtifact)] = &[\n",
    );
    for key in PRESETS {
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
