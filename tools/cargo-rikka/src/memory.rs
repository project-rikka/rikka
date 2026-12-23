use std::collections::{HashMap, HashSet};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context, Result};
use prost::Message;

use crate::protocol::reapi;
use crate::tree::Digest;

#[derive(Clone, PartialEq, Message)]
struct Record {
    #[prost(message, optional, tag = "1")]
    action: Option<reapi::Digest>,
    #[prost(message, optional, tag = "2")]
    result: Option<reapi::ActionResult>,
    #[prost(message, repeated, tag = "3")]
    present: Vec<reapi::Digest>,
}

#[derive(Debug)]
pub(crate) struct Memory {
    folder: PathBuf,
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    results: HashMap<Digest, reapi::ActionResult>,
    present: HashSet<Digest>,
}

impl Memory {
    pub(crate) fn open(folder: &Path) -> Result<Self> {
        std::fs::create_dir_all(folder.join("blobs"))
            .with_context(|| format!("failed to create {}", folder.display()))?;
        let mut state = State::default();
        let log = folder.join("log");
        if log.exists() {
            let bytes =
                std::fs::read(&log).with_context(|| format!("failed to read {}", log.display()))?;
            let mut rest = bytes.as_slice();
            while let Ok(record) = Record::decode_length_delimited(&mut rest) {
                state.learn(record)?;
                if rest.is_empty() {
                    break;
                }
            }
        }
        Ok(Self {
            folder: folder.to_owned(),
            state: Mutex::new(state),
        })
    }

    pub(crate) fn result(&self, action: &Digest) -> Option<reapi::ActionResult> {
        self.lock().results.get(action).cloned()
    }

    pub(crate) fn has(&self, digest: &Digest) -> bool {
        self.lock().present.contains(digest)
    }

    pub(crate) fn remember_result(
        &self,
        action: Digest,
        result: &reapi::ActionResult,
    ) -> Result<()> {
        self.append(Record {
            action: Some(action.to_message()),
            result: Some(result.clone()),
            present: Vec::new(),
        })
    }

    pub(crate) fn remember_present(&self, digests: &[Digest]) -> Result<()> {
        if digests.is_empty() {
            return Ok(());
        }
        self.append(Record {
            action: None,
            result: None,
            present: digests.iter().map(|digest| digest.to_message()).collect(),
        })
    }

    pub(crate) fn forget(&self) -> Result<()> {
        *self.lock() = State::default();
        let log = self.folder.join("log");
        std::fs::write(&log, []).with_context(|| format!("failed to empty {}", log.display()))
    }

    pub(crate) fn blob(&self, digest: &Digest) -> Option<Vec<u8>> {
        let bytes = std::fs::read(self.blob_path(digest)).ok()?;
        (Digest::of(&bytes) == *digest).then_some(bytes)
    }

    pub(crate) fn keep_blob(&self, digest: &Digest, bytes: &[u8]) -> Result<()> {
        let path = self.blob_path(digest);
        std::fs::write(&path, bytes).with_context(|| format!("failed to write {}", path.display()))
    }

    fn blob_path(&self, digest: &Digest) -> PathBuf {
        self.folder.join("blobs").join(digest.hash())
    }

    fn append(&self, record: Record) -> Result<()> {
        let path = self.folder.join("log");
        let mut state = self.lock();
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .and_then(|mut log| log.write_all(&record.encode_length_delimited_to_vec()))
            .with_context(|| format!("failed to append to {}", path.display()))?;
        state.learn(record)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state
            .lock()
            .expect("no holder of the memory's lock panics")
    }
}

impl State {
    fn learn(&mut self, record: Record) -> Result<()> {
        for digest in &record.present {
            self.present.insert(Digest::from_message(digest)?);
        }
        if let (Some(action), Some(result)) = (record.action, record.result) {
            self.results.insert(Digest::from_message(&action)?, result);
        }
        Ok(())
    }
}
