use std::sync::Arc;

use anyhow::Result;

use crate::plan::{Borrowed, Node, Placed};
use crate::protocol::reapi;
use crate::toolchain::Image;
use crate::tree::{Blobs, Digest, File, Folder, Source, Tree, store};

pub(crate) mod chromium;
pub(crate) mod rustc;
pub(crate) mod script;
pub(crate) mod steady;
pub(crate) mod tests;

pub(crate) const ROOT: &str = "/buildbuddy-execroot";
pub(crate) const PROGRAMS: &str = "bin";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Devices {
    #[default]
    None,
    System,
}

#[derive(Clone, Debug)]
pub(crate) struct Action {
    pub(crate) label: String,
    pub(crate) arguments: Vec<String>,
    pub(crate) environment: Vec<(String, String)>,
    pub(crate) inputs: Tree,
    pub(crate) lent: Vec<Arc<Folder>>,
    pub(crate) outputs: Vec<String>,
    pub(crate) image: Image,
    pub(crate) cpus: usize,
    pub(crate) memory: Option<&'static str>,
    pub(crate) devices: Devices,
    pub(crate) incremental: Option<String>,
}

impl Action {
    pub(crate) fn new(label: String, arguments: Vec<String>) -> Self {
        Self {
            label,
            arguments,
            environment: Vec::new(),
            inputs: Tree::default(),
            lent: Vec::new(),
            outputs: Vec::new(),
            image: Image::Core,
            cpus: 1,
            memory: None,
            devices: Devices::None,
            incremental: None,
        }
    }

    pub(crate) fn lend(&mut self, path: &str, folder: &Arc<Folder>) -> Result<()> {
        self.inputs.insert_folder(path, folder.digest)?;
        self.lent.push(folder.clone());
        Ok(())
    }

    pub(crate) fn add_file(&mut self, path: &str, file: File, bytes: Vec<u8>) -> Result<()> {
        self.inputs.insert_file(path, file)?;
        self.lent.push(Arc::new(Folder {
            digest: file.digest,
            blobs: Blobs::from([(file.digest, Source::Bytes(bytes.into()))]),
        }));
        Ok(())
    }

    pub(crate) fn borrow(&mut self, borrowed: &[Borrowed]) -> Result<()> {
        for Borrowed { path, node } in borrowed {
            match node {
                Node::File(file, folder) => {
                    self.inputs.insert_file(path, *file)?;
                    self.lent.push(folder.clone());
                }
                Node::Folder(folder) => self.lend(path, folder)?,
            }
        }
        Ok(())
    }

    pub(crate) fn add_code(&mut self, placed: &Placed) -> Result<()> {
        self.lend(&placed.folder, &placed.code)?;
        self.borrow(&placed.borrowed)
    }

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
            output_directory_format: reapi::command::OutputDirectoryFormat::TreeOnly.into(),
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

#[derive(Debug)]
pub(crate) struct Sealed {
    pub(crate) digest: Digest,
    pub(crate) blobs: Blobs,
}

pub(crate) fn owned<const N: usize>(pairs: [(&str, &str); N]) -> Vec<(String, String)> {
    pairs
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .to_vec()
}

pub(crate) fn inside(path: &str) -> String {
    format!("{ROOT}/{path}")
}
