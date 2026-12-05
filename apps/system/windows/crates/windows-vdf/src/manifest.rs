use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};
use std::str::FromStr;

use crate::error::ManifestError;
use crate::value::Object;

const VERB_PLACEHOLDER: &str = "%verb%";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolManifest {
    pub version: u32,
    pub commandline: CommandLine,
    pub require_tool_appid: Option<u32>,
    pub use_sessions: bool,
    pub unlisted: bool,
    pub compatmanager_layer_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandLine {
    program: PathBuf,
    arguments: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Verb {
    WaitForExitAndRun,
    Run,
    RunInPrefix,
    DestroyPrefix,
    GetCompatPath,
    GetNativePath,
}

impl TryFrom<&Object> for ToolManifest {
    type Error = ManifestError;

    fn try_from(root: &Object) -> Result<ToolManifest, ManifestError> {
        let manifest = root
            .object("manifest")
            .ok_or(ManifestError::Missing("manifest"))?;
        Ok(ToolManifest {
            version: number(manifest, "version")?.ok_or(ManifestError::Missing("version"))?,
            commandline: manifest
                .text("commandline")
                .ok_or(ManifestError::Missing("commandline"))?
                .parse()?,
            require_tool_appid: number(manifest, "require_tool_appid")?,
            use_sessions: flag(manifest, "use_sessions")?,
            unlisted: flag(manifest, "unlisted")?,
            compatmanager_layer_name: manifest.text("compatmanager_layer_name").map(str::to_owned),
        })
    }
}

impl FromStr for ToolManifest {
    type Err = ManifestError;

    fn from_str(text: &str) -> Result<ToolManifest, ManifestError> {
        ToolManifest::try_from(&text.parse::<Object>()?)
    }
}

fn number(object: &Object, key: &'static str) -> Result<Option<u32>, ManifestError> {
    object
        .text(key)
        .map(|text| {
            text.trim().parse().map_err(|_| ManifestError::Invalid {
                key,
                value: text.to_owned(),
            })
        })
        .transpose()
}

fn flag(object: &Object, key: &'static str) -> Result<bool, ManifestError> {
    match object.text(key).map(str::trim) {
        None | Some("0") => Ok(false),
        Some("1") => Ok(true),
        Some(other) => Err(ManifestError::Invalid {
            key,
            value: other.to_owned(),
        }),
    }
}

impl CommandLine {
    #[must_use]
    pub fn program(&self) -> &Path {
        &self.program
    }

    #[must_use]
    pub fn arguments(&self) -> &[String] {
        &self.arguments
    }

    #[must_use]
    pub fn argv(&self, tool: &Path, verb: Verb) -> Vec<OsString> {
        let mut argv = Vec::with_capacity(self.arguments.len() + 1);
        argv.push(tool.join(&self.program).into_os_string());
        argv.extend(
            self.arguments
                .iter()
                .map(|argument| OsString::from(argument.replace(VERB_PLACEHOLDER, verb.as_str()))),
        );
        argv
    }
}

impl FromStr for CommandLine {
    type Err = ManifestError;

    fn from_str(text: &str) -> Result<CommandLine, ManifestError> {
        let invalid = || ManifestError::Invalid {
            key: "commandline",
            value: text.to_owned(),
        };
        let mut tokens = text.split_ascii_whitespace();
        let program = tokens
            .next()
            .and_then(|program| program.strip_prefix('/'))
            .map(PathBuf::from)
            .ok_or_else(invalid)?;
        let contained = program.components().next().is_some()
            && program
                .components()
                .all(|component| matches!(component, Component::Normal(_)));
        if !contained {
            return Err(invalid());
        }
        let arguments: Vec<String> = tokens.map(str::to_owned).collect();
        if arguments
            .iter()
            .any(|argument| argument.replace(VERB_PLACEHOLDER, "").contains('%'))
        {
            return Err(invalid());
        }
        Ok(CommandLine { program, arguments })
    }
}

impl Verb {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Verb::WaitForExitAndRun => "waitforexitandrun",
            Verb::Run => "run",
            Verb::RunInPrefix => "runinprefix",
            Verb::DestroyPrefix => "destroyprefix",
            Verb::GetCompatPath => "getcompatpath",
            Verb::GetNativePath => "getnativepath",
        }
    }
}
