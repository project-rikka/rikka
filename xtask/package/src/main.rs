mod archive;
mod entries;
mod imports;
mod system;

use std::path::PathBuf;

use anyhow::Result;
use clap::Parser;

use crate::entries::{Entries, Placement};

#[derive(Parser)]
#[command(about = "Packs a portable Windows application as a deterministic ZIP")]
struct Arguments {
    #[arg(long, help = "the objdump that reads the imports of packed binaries")]
    objdump: PathBuf,
    #[arg(long)]
    output: PathBuf,
    #[arg(long, value_name = "EXE=ENTRY")]
    program: Placement,
    #[arg(long = "tree", value_name = "DIRECTORY=ENTRY")]
    trees: Vec<Placement>,
    #[arg(long = "file", value_name = "FILE=ENTRY")]
    files: Vec<Placement>,
}

fn main() -> Result<()> {
    let arguments = Arguments::parse();
    let mut entries = Entries::default();
    entries.program(&arguments.program)?;
    for tree in &arguments.trees {
        entries.tree(tree)?;
    }
    for file in &arguments.files {
        entries.file(file)?;
    }
    imports::check(&arguments.objdump, &entries)?;
    archive::write(&entries, &arguments.output)
}
