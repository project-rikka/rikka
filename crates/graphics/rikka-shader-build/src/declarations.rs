use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};

use rikka_spirv::{Encoding, Facts};

use crate::constant::constant;
use crate::error::{Error, Result};
use crate::{read, source_entry_points, write};

const LIBRARY: &str = "SLANG_LIBRARY";

#[derive(Clone, Debug)]
pub struct Objects {
    pub directory: PathBuf,
    pub included: String,
}

#[derive(Clone, Debug)]
pub struct Bundled {
    pub name: String,
    pub included: String,
}

#[derive(Clone, Debug)]
pub struct Module {
    pub path: PathBuf,
    pub bundled: Bundled,
}

pub fn declarations(objects: &[Objects], library: &[Module]) -> Result<String> {
    let mut named: BTreeMap<String, (Object, String)> = BTreeMap::new();
    for set in objects {
        for object in compiled(&set.directory)? {
            let name = constant(&object.stem);
            let included = format!("{}/{}", set.included, object.file);
            let path = object.path.clone();
            if let Some((first, _)) = named.insert(name.clone(), (object, included)) {
                return Err(Error::ConstantCollision {
                    constant: name,
                    first: first.path,
                    second: path,
                });
            }
        }
    }
    for module in library {
        if !source_entry_points(&module.path, &read(&module.path)?)?.is_empty() {
            return Err(Error::LibraryEntryPoint(module.path.clone()));
        }
    }
    let mut text = String::new();
    for (name, (object, included)) in &named {
        writeln!(
            text,
            "pub static {name}: {} = {};",
            object.encoding.shader_type(),
            object.facts()?.declaration(object.encoding, included)
        )
        .expect("writing to a String");
    }
    bundle(
        &mut text,
        LIBRARY,
        library.iter().map(|module| &module.bundled),
    );
    Ok(text)
}

pub fn write_declarations(output: &Path, objects: &[Objects], library: &[Module]) -> Result<()> {
    write(output, declarations(objects, library)?)
}

#[derive(Debug)]
struct Object {
    path: PathBuf,
    file: String,
    stem: String,
    encoding: Encoding,
}

impl Object {
    fn of(path: PathBuf) -> Option<Self> {
        let file = path.file_name()?.to_string_lossy().into_owned();
        let (stem, encoding) = Encoding::of_file(&file)?;
        Some(Self {
            stem: stem.to_owned(),
            path,
            file,
            encoding,
        })
    }

    fn facts(&self) -> Result<Facts> {
        let spirv_error = |source| Error::Spirv {
            path: self.path.clone(),
            source,
        };
        let bytes = std::fs::read(&self.path).map_err(|source| Error::Read {
            path: self.path.clone(),
            source,
        })?;
        let spirv = self.encoding.decode(bytes).map_err(spirv_error)?;
        Facts::of(&spirv).map_err(spirv_error)
    }
}

fn compiled(directory: &Path) -> Result<Vec<Object>> {
    let entries = std::fs::read_dir(directory).map_err(|source| Error::Read {
        path: directory.to_owned(),
        source,
    })?;
    let mut found = Vec::new();
    for entry in entries {
        let path = entry
            .map_err(|source| Error::Read {
                path: directory.to_owned(),
                source,
            })?
            .path();
        found.extend(Object::of(path));
    }
    found.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(found)
}

fn bundle<'a>(text: &mut String, name: &str, modules: impl Iterator<Item = &'a Bundled>) {
    let mut sorted: Vec<&Bundled> = modules.collect();
    if sorted.is_empty() {
        return;
    }
    sorted.sort_by(|left, right| left.name.cmp(&right.name));
    writeln!(text, "pub static {name}: &[(&str, &str)] = &[").expect("writing to a String");
    for module in sorted {
        writeln!(
            text,
            "    ({:?}, include_str!({:?})),",
            module.name, module.included
        )
        .expect("writing to a String");
    }
    writeln!(text, "];").expect("writing to a String");
}
