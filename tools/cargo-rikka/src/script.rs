use anyhow::{Result, bail};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Directives {
    pub(crate) libraries: Vec<String>,
    pub(crate) searches: Vec<String>,
    pub(crate) cfgs: Vec<String>,
    pub(crate) check_cfgs: Vec<String>,
    pub(crate) environment: Vec<(String, String)>,
    pub(crate) link_arguments: Vec<String>,
    pub(crate) metadata: Vec<(String, String)>,
    pub(crate) warnings: Vec<String>,
}

impl Directives {
    pub(crate) fn parse(output: &str) -> Result<Self> {
        let mut found = Self::default();
        for line in output.lines() {
            if let Some(directive) = line.strip_prefix("cargo::") {
                found.read(directive, false)?;
            } else if let Some(directive) = line.strip_prefix("cargo:") {
                found.read(directive, true)?;
            }
        }
        Ok(found)
    }

    fn read(&mut self, directive: &str, old: bool) -> Result<()> {
        let Some((key, value)) = directive.split_once('=') else {
            bail!("build script printed `cargo:{directive}`, which has no value");
        };
        let value = value.trim_end();
        match key {
            "rustc-link-lib" => self.libraries.push(value.to_owned()),
            "rustc-link-search" => self.searches.push(value.to_owned()),
            "rustc-flags" => self.read_flags(value)?,
            "rustc-cfg" => self.cfgs.push(value.to_owned()),
            "rustc-check-cfg" => self.check_cfgs.push(value.to_owned()),
            "rustc-env" => self.environment.push(pair(value)?),
            "rustc-link-arg" | "rustc-link-arg-bins" => self.link_arguments.push(value.to_owned()),
            "warning" => self.warnings.push(value.to_owned()),
            "error" => bail!("{value}"),
            "metadata" if !old => self.metadata.push(pair(value)?),
            "rerun-if-changed" | "rerun-if-env-changed" => {}
            _ if old => self.metadata.push((key.to_owned(), value.to_owned())),
            _ => bail!("build script printed the unsupported directive `cargo::{key}`"),
        }
        Ok(())
    }

    fn read_flags(&mut self, flags: &str) -> Result<()> {
        let mut words = flags.split_whitespace();
        while let Some(word) = words.next() {
            let (flag, value) = word.split_at(word.len().min(2));
            let value = match value {
                "" => words.next().unwrap_or_default(),
                value => value,
            };
            match flag {
                "-l" => self.libraries.push(value.to_owned()),
                "-L" => self.searches.push(value.to_owned()),
                _ => bail!("build script printed the unsupported flag `{word}` as rustc-flags"),
            }
        }
        Ok(())
    }
}

fn pair(text: &str) -> Result<(String, String)> {
    match text.split_once('=') {
        Some((key, value)) => Ok((key.to_owned(), value.to_owned())),
        None => bail!("build script printed `{text}` where NAME=VALUE belongs"),
    }
}
