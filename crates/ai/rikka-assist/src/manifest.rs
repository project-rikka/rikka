use std::ffi::OsStr;
use std::io::Write;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use rikka_mcp::protocol::Tool;
use rikka_tool::ToolKit;
use serde::{Deserialize, Serialize};

use crate::catalog::{exposed, listed};
use crate::error::{Error, Result};
use crate::guide::{Chapter, GUIDE, Handbook};
use crate::offering::Offering;
use crate::reaching::{Opening, declaration, function};

pub(crate) const DESCRIBE_FLAG: &str = "--describe";

const PATIENCE: Duration = Duration::from_secs(20);

const DISPLAYS: [&str; 3] = ["WAYLAND_DISPLAY", "WAYLAND_SOCKET", "DISPLAY"];

/// What an app's tools are, readable without opening the app.
///
/// `<program> --describe` prints it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    kit: String,
    title: String,
    about: String,
    instructions: String,
    guides: Vec<Chapter>,
    pub(crate) tools: Vec<Tool>,
}

impl Manifest {
    pub(crate) fn new(offering: &Offering, declared: &[rikka_tool::Tool]) -> Manifest {
        let implementation = offering.implementation();
        Manifest {
            kit: offering.kit().to_owned(),
            title: implementation.named().to_owned(),
            about: implementation.description.clone().unwrap_or_default(),
            instructions: offering.instructions().to_owned(),
            guides: offering.handbook().chapters().to_vec(),
            tools: listed(offering, declared),
        }
    }

    /// Asks an installed program what tools it has. It gets no display, so a program that does
    /// not know the question cannot open a window instead of answering.
    pub async fn read(program: impl AsRef<Path>) -> Result<Manifest> {
        let program = program.as_ref();
        let undescribed = |reason: String| Error::Undescribed {
            program: program.to_owned(),
            reason,
        };
        let mut command = tokio::process::Command::new(program);
        for display in DISPLAYS {
            command.env_remove(display);
        }
        let running = command
            .arg(DESCRIBE_FLAG)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .output();
        let output = tokio::time::timeout(PATIENCE, running)
            .await
            .map_err(|_| undescribed("no answer in time".to_owned()))?
            .map_err(|error| undescribed(error.to_string()))?;
        if !output.status.success() {
            return Err(undescribed(output.status.to_string()));
        }
        serde_json::from_slice(&output.stdout).map_err(|error| undescribed(error.to_string()))
    }

    pub(crate) fn print(&self) -> Result<()> {
        let mut described = serde_json::to_vec(self).map_err(std::io::Error::other)?;
        described.push(b'\n');
        std::io::stdout().write_all(&described)?;
        Ok(())
    }

    #[must_use]
    pub fn kit(&self) -> &str {
        &self.kit
    }

    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    #[must_use]
    pub fn about(&self) -> &str {
        &self.about
    }

    /// The app's tools, each opening the app through `opening` when it is called.
    #[must_use]
    pub fn toolkit(&self, opening: &Opening) -> ToolKit {
        let guide = exposed(&self.kit, GUIDE);
        let handbook = Handbook::new(&self.guides);
        ToolKit::new(&self.kit)
            .with_description(&self.about)
            .with_instructions(&self.instructions)
            .with_functions(self.tools.iter().filter_map(|tool| {
                match tool.name == guide && !handbook.is_empty() {
                    true => declaration(&self.title, tool)
                        .map(|declared| handbook.clone().into_function(declared)),
                    false => function(&self.title, tool, opening),
                }
            }))
    }
}

pub(crate) fn describing() -> bool {
    std::env::args_os()
        .nth(1)
        .is_some_and(|argument| argument == OsStr::new(DESCRIBE_FLAG))
}
