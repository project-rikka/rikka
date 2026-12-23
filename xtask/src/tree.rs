use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::builder::{self, Built};
use crate::shipped::{
    Contents, MATERIAL_FONT, MATERIAL_LISTING, Provision, SHARED, SYMBOLIC_ICON_DIRECTORY, Shared,
    Supplied,
};
use crate::{host, nix};

pub(crate) const BIN: &str = "bin";

const BINDIR: &str = "@BINDIR@";

const TEMPLATE_SUFFIX: &str = ".in";

const SYMBOLIC_SUFFIX: &str = "-symbolic.svg";

#[derive(Debug, Default)]
pub(crate) struct Laid {
    pub(crate) programs: Vec<PathBuf>,
    pub(crate) data: Vec<PathBuf>,
    pub(crate) templates: Vec<PathBuf>,
}

impl Laid {
    pub(crate) fn files(&self) -> impl Iterator<Item = &Path> {
        self.programs
            .iter()
            .chain(&self.data)
            .chain(&self.templates)
            .map(PathBuf::as_path)
    }
}

pub(crate) fn programs(parts: &[Contents]) -> impl Iterator<Item = &'static str> + '_ {
    parts
        .iter()
        .flat_map(|part| part.programs)
        .map(|program| program.name)
}

pub(crate) fn shared_reached(built: &Built, programs: &[&str]) -> Result<Vec<&'static Shared>> {
    let mut reached = BTreeSet::new();
    for program in programs {
        reached.extend(built.packages(program)?);
    }
    Ok(SHARED
        .iter()
        .filter(|shared| {
            reached
                .iter()
                .any(|package| package.as_str() == shared.library)
        })
        .collect())
}

pub(crate) fn development_paths<'s>(
    workspace: &Path,
    used: &[&'s Shared],
) -> Result<Vec<(&'s Shared, PathBuf)>> {
    let supplied: Vec<&str> = used
        .iter()
        .filter(|shared| shared.provision != Provision::Engine)
        .map(|shared| shared.name)
        .collect();
    let mut trees = nix::shipped(workspace, &supplied)?;
    used.iter()
        .map(|&shared| {
            let path = match shared.provision {
                Provision::Flake | Provision::Asset => trees
                    .remove(shared.name)
                    .context("every supplied tree was realised")?,
                Provision::Engine => builder::development_engine(workspace)?,
            };
            Ok((shared, path))
        })
        .collect()
}

pub(crate) fn lay(
    workspace: &Path,
    built: &Built,
    parts: &[Contents],
    prefix: &Path,
    root: &Path,
) -> Result<Laid> {
    let mut laid = Laid::default();
    let symbols = if parts.iter().any(|part| !part.icons.is_empty()) {
        Some(Symbols::realise(workspace)?)
    } else {
        None
    };
    for part in parts {
        laid.programs.extend(programs_of(part, built, root)?);
        laid.data.extend(data_of(part, workspace, root)?);
        laid.templates
            .extend(templates_of(part, workspace, prefix, root)?);
        if let Some(symbols) = &symbols {
            laid.data.extend(icons_of(part, symbols, root)?);
        }
        laid.data.extend(completions_of(part, root)?);
    }
    Ok(laid)
}

pub(crate) fn link_shared(root: &Path, trees: &[(&Shared, PathBuf)]) -> Result<()> {
    for (shared, path) in trees {
        host::symlink(path, &root.join(shared.into))?;
    }
    Ok(())
}

#[derive(Debug)]
struct Symbols {
    listing: PathBuf,
    font: PathBuf,
}

impl Symbols {
    fn realise(workspace: &Path) -> Result<Self> {
        let trees = nix::shipped(workspace, &[MATERIAL_LISTING.tree, MATERIAL_FONT.tree])?;
        let file = |supplied: Supplied| {
            trees
                .get(supplied.tree)
                .map(|tree| tree.join(supplied.file))
                .context("every symbol tree was realised")
        };
        Ok(Self {
            listing: file(MATERIAL_LISTING)?,
            font: file(MATERIAL_FONT)?,
        })
    }
}

fn programs_of(part: &Contents, built: &Built, root: &Path) -> Result<Vec<PathBuf>> {
    let mut laid = Vec::new();
    for program in part.programs {
        let install = root.join(BIN).join(program.installed);
        host::copy(built.program(program.name)?, &install)?;
        host::set_mode(&install, 0o755)?;
        laid.push(install);
    }
    Ok(laid)
}

fn data_of(part: &Contents, workspace: &Path, root: &Path) -> Result<Vec<PathBuf>> {
    let mut laid = Vec::new();
    for data in part.data {
        let source = workspace.join(data.source);
        let install = root.join(data.into).join(file_name(&source)?);
        host::copy(&source, &install)?;
        host::set_mode(&install, 0o644)?;
        laid.push(install);
    }
    Ok(laid)
}

fn templates_of(
    part: &Contents,
    workspace: &Path,
    prefix: &Path,
    root: &Path,
) -> Result<Vec<PathBuf>> {
    let bindir = prefix.join(BIN);
    let mut laid = Vec::new();
    for template in part.templates {
        let source = workspace.join(template.source);
        let name = file_name(&source)?;
        let Some(filled) = name.strip_suffix(TEMPLATE_SUFFIX) else {
            bail!(
                "template {} does not end in {TEMPLATE_SUFFIX}",
                source.display()
            );
        };
        let install = root.join(template.into).join(filled);
        let text = host::read(&source)?;
        let contents = text.replace(BINDIR, &bindir.to_string_lossy());
        host::write(&install, contents)?;
        host::set_mode(&install, 0o644)?;
        laid.push(install);
    }
    Ok(laid)
}

fn icons_of(part: &Contents, symbols: &Symbols, root: &Path) -> Result<Vec<PathBuf>> {
    let mut laid = Vec::new();
    for icon in part.icons {
        let drawn = rikka_symbols_scanner::symbolic_icon(
            &symbols.listing,
            &symbols.font,
            icon.symbol,
            rikka_symbols_scanner::Fill::Filled,
        )
        .with_context(|| format!("failed to render symbolic icon of {}", icon.application))?;
        let install = root
            .join(SYMBOLIC_ICON_DIRECTORY)
            .join(format!("{}{SYMBOLIC_SUFFIX}", icon.application));
        host::write(&install, &drawn)?;
        host::set_mode(&install, 0o644)?;
        laid.push(install);
    }
    Ok(laid)
}

fn completions_of(part: &Contents, root: &Path) -> Result<Vec<PathBuf>> {
    let mut laid = Vec::new();
    for completion in part.completions {
        let mut script = Vec::new();
        cli_command::write_completions(completion.shell, &mut script);
        let install = root.join(completion.into).join(completion.file);
        host::write(&install, script)?;
        host::set_mode(&install, 0o644)?;
        laid.push(install);
    }
    Ok(laid)
}

pub(crate) fn listed(folder: &Path) -> Result<Vec<PathBuf>> {
    Ok(host::entries(folder)?
        .into_iter()
        .filter(|path| path.is_file())
        .collect())
}

fn file_name(path: &Path) -> Result<String> {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .with_context(|| format!("{} names no file", path.display()))
}
