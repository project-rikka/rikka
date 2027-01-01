mod kind;
mod scope;
mod shape;

use std::error::Error;
use std::fmt::Write as _;
use std::path::PathBuf;

use rikka_vulkan_scanner::Registry;

use crate::kind::{Access, Count, Kind, Target};
use crate::scope::Scope;
use crate::shape::Shapes;

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed=build");
    let registry = Registry::khronos()?;
    let scope = Scope::of(&registry);
    let tables = Tables::of(&Shapes::new(&registry), &scope)?;
    let out = PathBuf::from(std::env::var("OUT_DIR")?);
    std::fs::write(out.join("tables.rs"), tables.written()?)?;
    Ok(())
}

struct Command<'a> {
    name: &'a str,
    is_of_physical_device: bool,
    floats: u32,
    parameters: Vec<Kind<'a>>,
}

struct Structure<'a> {
    name: &'a str,
    sort: Option<i64>,
    members: Vec<Kind<'a>>,
}

struct Choice<'a> {
    name: &'a str,
    kinds: Vec<(Vec<i64>, Kind<'a>)>,
}

struct Tables<'a> {
    commands: Vec<Command<'a>>,
    extensions: Vec<&'a str>,
    structures: Vec<Structure<'a>>,
    choices: Vec<Choice<'a>>,
}

impl<'a> Tables<'a> {
    fn of(shapes: &Shapes<'a>, scope: &Scope<'a>) -> Result<Self, Box<dyn Error>> {
        let commands = scope.commands.iter().map(|&name| {
            let (floats, parameters) = shapes.command(name)?;
            Ok(Command {
                name,
                is_of_physical_device: shapes.is_of_physical_device(name),
                floats,
                parameters,
            })
        });
        let mut structures = Vec::new();
        let mut choices = Vec::new();
        for &name in &scope.records {
            if shapes.is_chosen(name)? {
                let kinds = shapes.choice(name)?;
                choices.push(Choice { name, kinds });
            } else if shapes.is_converted(name) {
                let (sort, members) = shapes.structure(name)?;
                structures.push(Structure {
                    name,
                    sort,
                    members,
                });
            }
        }
        Ok(Self {
            commands: commands.collect::<Result<_, Box<dyn Error>>>()?,
            extensions: scope.extensions.iter().copied().collect(),
            structures,
            choices,
        })
    }

    fn written(&self) -> Result<String, Box<dyn Error>> {
        let mut out = String::new();
        writeln!(out, "/// The commands programs may call, by their names.")?;
        let count = self.commands.len();
        writeln!(out, "pub static COMMANDS: [Command; {count}] = [")?;
        for command in &self.commands {
            let Command {
                name,
                is_of_physical_device,
                floats,
                ..
            } = command;
            let parameters = self.list(&command.parameters)?;
            writeln!(
                out,
                "Command {{ name: {name:?}, is_of_physical_device: {is_of_physical_device}, \
                 floats: {floats:#x}, parameters: &[{parameters}] }},"
            )?;
        }
        writeln!(out, "];")?;
        writeln!(out, "/// The extensions whose commands are among these.")?;
        let count = self.extensions.len();
        writeln!(out, "pub static EXTENSIONS: [&str; {count}] = [")?;
        for extension in &self.extensions {
            writeln!(out, "{extension:?},")?;
        }
        writeln!(out, "];")?;
        let count = self.structures.len();
        writeln!(
            out,
            "pub(crate) static STRUCTURES: [Structure; {count}] = ["
        )?;
        for structure in &self.structures {
            let Structure { name, sort, .. } = structure;
            let members = self.list(&structure.members)?;
            writeln!(
                out,
                "Structure {{ name: {name:?}, sort: {sort:?}, members: &[{members}] }},"
            )?;
        }
        writeln!(out, "];")?;
        let count = self.choices.len();
        writeln!(out, "pub(crate) static CHOICES: [Choice; {count}] = [")?;
        for choice in &self.choices {
            let name = choice.name;
            writeln!(out, "Choice {{ name: {name:?}, kinds: &[")?;
            for (values, kind) in &choice.kinds {
                writeln!(out, "(&{values:?}, {}),", self.kind(kind)?)?;
            }
            writeln!(out, "] }},")?;
        }
        writeln!(out, "];")?;
        Ok(out)
    }

    fn list(&self, kinds: &[Kind<'a>]) -> Result<String, Box<dyn Error>> {
        let written = kinds.iter().map(|kind| self.kind(kind));
        Ok(written.collect::<Result<Vec<_>, _>>()?.join(", "))
    }

    fn kind(&self, kind: &Kind<'a>) -> Result<String, Box<dyn Error>> {
        Ok(match *kind {
            Kind::Plain(4, 4) => "INT".to_owned(),
            Kind::Plain(8, 8) => "LONG".to_owned(),
            Kind::Plain(len, alignment) => format!("Kind::Plain({len}, {alignment})"),
            Kind::Word => "WORD".to_owned(),
            Kind::Objects(count) => format!("Kind::Objects({count})"),
            Kind::Inline(name) => format!("Kind::Inline({})", self.structure(name)?),
            Kind::Choice(name, selector) => {
                let at = self
                    .choices
                    .binary_search_by(|choice| choice.name.cmp(name));
                let at = at.map_err(|_| format!("{name} is not among the choices"))?;
                format!("Kind::Choice({at}, {selector})")
            }
            Kind::Next => "Kind::Next".to_owned(),
            Kind::Ignored => "Kind::Ignored".to_owned(),
            Kind::To(target, count, access) => {
                let target = match target {
                    Target::Words => "Target::Words".to_owned(),
                    Target::Objects => "Target::Objects".to_owned(),
                    Target::Structures(name) => {
                        format!("Target::Structures({})", self.structure(name)?)
                    }
                    Target::Addresses(name) => {
                        format!("Target::Addresses({})", self.structure(name)?)
                    }
                };
                let count = match count {
                    Count::One => "Count::One".to_owned(),
                    Count::Member(at) => format!("Count::Member({at})"),
                    Count::Behind(at) => format!("Count::Behind({at})"),
                    Count::Through(at, member) => format!("Count::Through({at}, {member})"),
                };
                let access = match access {
                    Access::Read => "Access::Read",
                    Access::Write => "Access::Write",
                };
                format!("Kind::To({target}, {count}, {access})")
            }
        })
    }

    fn structure(&self, name: &str) -> Result<usize, Box<dyn Error>> {
        let at = self
            .structures
            .binary_search_by(|structure| structure.name.cmp(name));
        Ok(at.map_err(|_| format!("{name} is not among the structures"))?)
    }
}
