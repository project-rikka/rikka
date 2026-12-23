use std::error::Error;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use rikka_shader_build::{Package, in_shards, modules};
use rikka_shader_programs::{
    BuiltinTemplate, builtin_source, compile_template, effect_declarations, effect_programs,
    template_declaration, write_effect, write_template,
};
use rikka_slang::{Compiler, Optimization};

type Failure = Box<dyn Error + Send + Sync>;

const EFFECTS: &str = "effects";

struct Compilers {
    optimized: Compiler,
    draft: Compiler,
}

impl Compilers {
    fn new(library: &[(String, String)]) -> Result<Self, Failure> {
        let compiler = |optimization| {
            library
                .iter()
                .fold(
                    Compiler::builder().optimization(optimization),
                    |builder, (name, text)| builder.module(name, text.clone()),
                )
                .build()
        };
        Ok(Self {
            optimized: compiler(Optimization::High)?,
            draft: compiler(Optimization::None)?,
        })
    }
}

enum Program {
    Template(BuiltinTemplate),
    Effect(PathBuf),
}

impl Program {
    fn name(&self) -> String {
        match self {
            Self::Template(template) => template.id().replace('/', "_"),
            Self::Effect(source) => source
                .file_stem()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
        }
    }

    fn folder(&self) -> String {
        match self {
            Self::Template(_) => format!("programs/templates/{}", self.name()),
            Self::Effect(_) => format!("programs/effects/{}", self.name()),
        }
    }

    fn build(&self, compilers: &Compilers, out: &Path) -> Result<(), Failure> {
        let output = out.join(self.folder());
        std::fs::create_dir_all(&output)?;
        match self {
            Self::Template(template) => {
                let compiled = compile_template(
                    &compilers.optimized,
                    Some(&compilers.draft),
                    template.id(),
                    &builtin_source(template.module()),
                )
                .map_err(|error| format!("{}: {error}", template.id()))?;
                write_template(&output, compiled)?;
            }
            Self::Effect(source) => {
                let programs = effect_programs(
                    &compilers.optimized,
                    &self.name(),
                    &std::fs::read_to_string(source)?,
                )
                .map_err(|error| format!("{}: {error}", source.display()))?;
                if programs.is_empty() {
                    return Err(format!("{} declares no entry point", source.display()).into());
                }
                write_effect(&output, &programs)?;
            }
        }
        Ok(())
    }
}

fn effects(folder: &Path) -> Result<Vec<PathBuf>, Failure> {
    let mut found = std::fs::read_dir(folder)?
        .map(|entry| Ok(entry?.path()))
        .collect::<Result<Vec<PathBuf>, Failure>>()?;
    found.sort();
    Ok(found)
}

fn listing(programs: &[Program], out: &Path) -> Result<String, Failure> {
    let mut templates = String::new();
    let mut effects = String::new();
    for program in programs {
        let folder = program.folder();
        match program {
            Program::Template(_) => writeln!(
                templates,
                "    {},",
                template_declaration(&out.join(&folder), &folder)?
            )?,
            Program::Effect(_) => {
                for declaration in
                    effect_declarations(&program.name(), &out.join(&folder), &folder)?
                {
                    writeln!(effects, "    {declaration},")?;
                }
            }
        }
    }
    Ok(format!(
        "pub static TEMPLATES: [rikka_shader_programs::TemplateArtifact; \
         rikka_shader_programs::BuiltinTemplate::COUNT] = [\n{templates}];\n\n\
         pub static EFFECTS: &[rikka_shader_programs::EffectArtifact] = &[\n{effects}];\n"
    ))
}

fn main() -> Result<(), Failure> {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    let out = PathBuf::from(std::env::var("OUT_DIR")?);
    let library = modules(&root.join("lib"))?
        .into_iter()
        .map(|module| Ok((module.bundled.name, std::fs::read_to_string(module.path)?)))
        .collect::<Result<Vec<_>, Failure>>()?;
    let programs: Vec<Program> = BuiltinTemplate::ALL
        .into_iter()
        .map(Program::Template)
        .chain(
            effects(&root.join(EFFECTS))?
                .into_iter()
                .map(Program::Effect),
        )
        .collect();
    in_shards(
        &programs,
        || Compilers::new(&library),
        |compilers, program| program.build(compilers, &out),
    )?;
    Package::from_environment()?
        .excluding(EFFECTS)
        .packed()
        .precise_floating_point()
        .build()?;
    std::fs::write(out.join("programs.rs"), listing(&programs, &out)?)?;
    Ok(())
}
