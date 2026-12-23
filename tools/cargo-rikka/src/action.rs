use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use crate::protocol::reapi;
use crate::tree::{Blobs, Digest, File, Folder, Tree, store};

pub(crate) const ROOT: &str = "/buildbuddy-execroot";

#[derive(Clone, Debug)]
pub(crate) struct Action {
    pub(crate) label: String,
    pub(crate) arguments: Vec<String>,
    pub(crate) environment: Vec<(String, String)>,
    pub(crate) inputs: Tree,
    pub(crate) lent: Vec<Arc<Folder>>,
    pub(crate) outputs: Vec<String>,
}

#[derive(Debug)]
pub(crate) struct Sealed {
    pub(crate) digest: Digest,
    pub(crate) blobs: Blobs,
}

impl Action {
    pub(crate) fn seal(&self, platform: &reapi::Platform) -> Sealed {
        let mut blobs = Blobs::new();
        let input_root = self.inputs.seal(&mut blobs);
        let mut environment = self.environment.clone();
        environment.sort();
        let mut outputs = self.outputs.clone();
        outputs.sort();
        let command = reapi::Command {
            arguments: self.arguments.clone(),
            environment_variables: environment
                .into_iter()
                .map(|(name, value)| reapi::command::EnvironmentVariable { name, value })
                .collect(),
            output_paths: outputs,
            output_directory_format: reapi::command::OutputDirectoryFormat::TreeAndDirectory.into(),
            ..Default::default()
        };
        let command = store(&command, &mut blobs);
        let action = reapi::Action {
            command_digest: Some(command.to_message()),
            input_root_digest: Some(input_root.to_message()),
            platform: Some(platform.clone()),
            ..Default::default()
        };
        let digest = store(&action, &mut blobs);
        Sealed { digest, blobs }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Origin {
    Remembered,
    Cached,
    Executed(Duration),
}

#[derive(Debug)]
pub(crate) struct Finished {
    pub(crate) origin: Origin,
    pub(crate) exit_code: i32,
    pub(crate) stdout: String,
    pub(crate) stderr: String,
    pub(crate) files: BTreeMap<String, File>,
    pub(crate) folders: BTreeMap<String, Arc<Folder>>,
}
