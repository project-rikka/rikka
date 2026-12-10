use std::path::{Path, PathBuf};

use rikka_spirv::{Encoding, Facts};

use crate::builtin::TemplateManifest;
use crate::effect::EffectProgram;
use crate::template::CompiledTemplate;
use crate::variant::Variant;

const MANIFEST: &str = "manifest.json";

const LAYOUT_EXTENSION: &str = "json";

const ENCODING: Encoding = Encoding::Packed;

#[derive(Debug, thiserror::Error)]
pub enum ArtifactError {
    #[error("failed to read {path}: {source}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("failed to write {path}: {source}")]
    Write {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{path}: {source}")]
    Spirv {
        path: PathBuf,
        source: rikka_spirv::Error,
    },
    #[error("failed to encode an artifact description: {0}")]
    Description(#[from] serde_json::Error),
}

pub fn write_template(output: &Path, compiled: CompiledTemplate) -> Result<(), ArtifactError> {
    create_directory(output)?;
    for (variant, words) in Variant::ALL.iter().zip(&compiled.variants) {
        write_shader(output, variant.entry(), rikka_spirv::bytes(words))?;
    }
    let manifest = TemplateManifest {
        schema: compiled.schema,
        deforms: compiled.deforms,
        scatters: compiled.scatters,
    };
    write(&output.join(MANIFEST), serde_json::to_string(&manifest)?)
}

pub fn write_effect(output: &Path, programs: &[EffectProgram]) -> Result<(), ArtifactError> {
    create_directory(output)?;
    for program in programs {
        write_shader(output, &program.entry, rikka_spirv::bytes(&program.spirv))?;
        write(
            &output.join(format!("{}.{LAYOUT_EXTENSION}", program.entry)),
            serde_json::to_string(&program.layout)?,
        )?;
    }
    Ok(())
}

pub fn template_declaration(directory: &Path, included: &str) -> Result<String, ArtifactError> {
    let variants = Variant::ALL
        .iter()
        .map(|variant| shader_declaration(directory, included, variant.entry()))
        .collect::<Result<Vec<_>, _>>()?
        .join(", ");
    Ok(format!(
        "rikka_shader_programs::TemplateArtifact {{ manifest: include_str!(\"{included}/{MANIFEST}\"), variants: [{variants}] }}"
    ))
}

pub fn effect_declarations(
    program: &str,
    directory: &Path,
    included: &str,
) -> Result<Vec<String>, ArtifactError> {
    shader_entries(directory)?
        .into_iter()
        .map(|entry| {
            let shader = shader_declaration(directory, included, &entry)?;
            Ok(format!(
                "rikka_shader_programs::EffectArtifact {{ program: {program:?}, entry: {entry:?}, shader: {shader}, layout: include_str!(\"{included}/{entry}.{LAYOUT_EXTENSION}\") }}"
            ))
        })
        .collect()
}

fn write_shader(directory: &Path, entry: &str, spirv: Vec<u8>) -> Result<(), ArtifactError> {
    let path = shader_path(directory, entry);
    let encoded = ENCODING
        .encode(spirv)
        .map_err(|source| ArtifactError::Spirv {
            path: path.clone(),
            source,
        })?;
    write(&path, encoded)
}

fn shader_entries(directory: &Path) -> Result<Vec<String>, ArtifactError> {
    let read_error = |source| ArtifactError::Read {
        path: directory.to_owned(),
        source,
    };
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(directory).map_err(read_error)? {
        let name = entry.map_err(read_error)?.file_name();
        if let Some((stem, ENCODING)) = Encoding::of_file(&name.to_string_lossy()) {
            entries.push(stem.to_owned());
        }
    }
    entries.sort();
    Ok(entries)
}

fn shader_declaration(
    directory: &Path,
    included: &str,
    entry: &str,
) -> Result<String, ArtifactError> {
    let path = shader_path(directory, entry);
    let encoded = std::fs::read(&path).map_err(|source| ArtifactError::Read {
        path: path.clone(),
        source,
    })?;
    let facts = ENCODING
        .decode(encoded)
        .and_then(|spirv| Facts::of(&spirv))
        .map_err(|source| ArtifactError::Spirv { path, source })?;
    Ok(facts.declaration(
        ENCODING,
        &format!("{included}/{entry}.{}", ENCODING.extension()),
    ))
}

fn shader_path(directory: &Path, entry: &str) -> PathBuf {
    directory.join(format!("{entry}.{}", ENCODING.extension()))
}

fn create_directory(path: &Path) -> Result<(), ArtifactError> {
    std::fs::create_dir_all(path).map_err(|source| ArtifactError::Write {
        path: path.to_owned(),
        source,
    })
}

fn write(path: &Path, contents: impl AsRef<[u8]>) -> Result<(), ArtifactError> {
    std::fs::write(path, contents).map_err(|source| ArtifactError::Write {
        path: path.to_owned(),
        source,
    })
}
