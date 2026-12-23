use std::collections::HashMap;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use prost::Message;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::{Semaphore, SemaphorePermit, oneshot};

use super::sandbox::Sandbox;
use super::{Blobbed, Finished, Origin, finish};
use crate::actions::{Action, Devices, ROOT, Sealed};
use crate::protocol::reapi;
use crate::store::{Lock, Store, make_folder};
use crate::tree::{Blobs, Digest, File, Source, Visitor, store};

const INCREMENTAL: &str = "incremental";
const METADATA_READY: &str = "\"emit\":\"metadata\"";
const KILLED: i32 = 128;

#[derive(Debug)]
pub(crate) struct Local {
    store: Arc<Store>,
    sandbox: Sandbox,
    worktree: PathBuf,
    cpus: Semaphore,
    count: usize,
}

struct Ran {
    exit_code: i32,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    took: Duration,
}

struct Claim<'a> {
    _cpus: SemaphorePermit<'a>,
    _lock: Lock,
}

struct Prepared {
    folder: tempfile::TempDir,
    command: Command,
}

impl Local {
    pub(crate) fn new(store: Store, sandbox: Sandbox, worktree: PathBuf) -> Self {
        let count = std::thread::available_parallelism().map_or(1, usize::from);
        Self {
            store: Arc::new(store),
            sandbox,
            worktree,
            cpus: Semaphore::new(count),
            count,
        }
    }

    pub(crate) fn store(&self) -> &Store {
        &self.store
    }

    pub(crate) async fn run(&self, action: &Action) -> Result<Finished> {
        let sealed = action.seal(&reapi::Platform::default());
        if let Some(result) = self.remembered(&sealed.digest) {
            return self.finish(result, Origin::Remembered).await;
        }
        let _claim = self.claim(action, &sealed.digest).await?;
        if let Some(result) = self.remembered(&sealed.digest) {
            return self.finish(result, Origin::Cached).await;
        }
        let mut prepared = self.prepare(action, &sealed).await?;
        let started = Instant::now();
        let output = prepared
            .command
            .output()
            .await
            .context("failed to start bubblewrap")?;
        let ran = Ran {
            exit_code: exit_code(output.status),
            stdout: output.stdout,
            stderr: output.stderr,
            took: started.elapsed(),
        };
        self.collect(action, &sealed.digest, prepared.folder.path(), ran)
            .await
    }

    pub(crate) async fn run_pipelined(
        &self,
        interface: &Action,
        object: &Action,
        ready: oneshot::Sender<Finished>,
    ) -> Result<Finished> {
        let platform = reapi::Platform::default();
        let interface_digest = interface.seal(&platform).digest;
        let sealed = object.seal(&platform);
        let mut ready = Some(ready);
        let digests = (&interface_digest, &sealed.digest);
        if let Some(finished) = self
            .hand_over(digests, &mut ready, Origin::Remembered)
            .await?
        {
            return Ok(finished);
        }
        let _claim = self.claim(object, &sealed.digest).await?;
        if let Some(finished) = self.hand_over(digests, &mut ready, Origin::Cached).await? {
            return Ok(finished);
        }
        let mut prepared = self.prepare(object, &sealed).await?;
        let root = prepared.folder.path().to_owned();
        let started = Instant::now();
        let mut child = prepared
            .command
            .spawn()
            .context("failed to start bubblewrap")?;
        let mut lines = BufReader::new(child.stderr.take().context("stderr is piped")?).lines();
        let mut stdout = child.stdout.take().context("stdout is piped")?;
        let mut stderr = Vec::new();
        while let Some(line) = lines.next_line().await? {
            if line.contains(METADATA_READY) && ready.is_some() {
                let ran = Ran {
                    exit_code: 0,
                    stdout: Vec::new(),
                    stderr: stderr.clone(),
                    took: started.elapsed(),
                };
                let finished = self
                    .collect(interface, &interface_digest, &root, ran)
                    .await?;
                send(&mut ready, finished);
                continue;
            }
            stderr.extend_from_slice(line.as_bytes());
            stderr.push(b'\n');
        }
        let mut printed = Vec::new();
        stdout.read_to_end(&mut printed).await?;
        let status = child.wait().await?;
        let ran = Ran {
            exit_code: exit_code(status),
            stdout: printed,
            stderr,
            took: started.elapsed(),
        };
        self.collect(object, &sealed.digest, &root, ran).await
    }

    pub(crate) async fn download(&self, url: &str, sha256: &str) -> Result<File> {
        if let Some(file) = self.store.downloaded(sha256).map(File::plain)
            && self.store.has(&file)
        {
            return Ok(file);
        }
        let folder = self.store.work_folder()?;
        let path = folder.path().join("download");
        let status = Command::new("curl")
            .args(["--fail", "--silent", "--show-error", "--location"])
            .args(["--retry", "3", "--output"])
            .arg(&path)
            .arg(url)
            .stdin(Stdio::null())
            .status()
            .await
            .context("failed to start curl")?;
        if !status.success() {
            bail!("failed to download {url}");
        }
        let store = self.store.clone();
        let expected = sha256.to_owned();
        let source = url.to_owned();
        tokio::task::spawn_blocking(move || {
            let found = Digest::of_file(&path)?.hash();
            if found != expected {
                bail!("{source} has the SHA-256 {found} instead of {expected}");
            }
            let file = store.adopt(&path, false)?;
            store.remember_download(&file.digest)?;
            drop(folder);
            Ok(file)
        })
        .await?
    }

    async fn hand_over(
        &self,
        (interface, object): (&Digest, &Digest),
        ready: &mut Option<oneshot::Sender<Finished>>,
        origin: Origin,
    ) -> Result<Option<Finished>> {
        if ready.is_some()
            && let Some(result) = self.remembered(interface)
        {
            send(ready, self.finish(result, origin).await?);
        }
        match self.remembered(object).filter(|_| ready.is_none()) {
            Some(result) => self.finish(result, origin).await.map(Some),
            None => Ok(None),
        }
    }

    async fn claim(&self, action: &Action, digest: &Digest) -> Result<Claim<'_>> {
        let cpus = self.reserve(action).await?;
        if let Some(lock) = self.store.try_lock(digest)? {
            return Ok(Claim {
                _cpus: cpus,
                _lock: lock,
            });
        }
        drop(cpus);
        let (store, digest) = (self.store.clone(), *digest);
        let lock = tokio::task::spawn_blocking(move || store.lock(&digest)).await??;
        Ok(Claim {
            _cpus: self.reserve(action).await?,
            _lock: lock,
        })
    }

    async fn reserve(&self, action: &Action) -> Result<SemaphorePermit<'_>> {
        let wanted = action.cpus.clamp(1, self.count);
        Ok(self.cpus.acquire_many(u32::try_from(wanted)?).await?)
    }

    fn remembered(&self, digest: &Digest) -> Option<reapi::ActionResult> {
        self.store
            .result(digest)
            .filter(|result| self.store.holds(result))
    }

    async fn finish(&self, result: reapi::ActionResult, origin: Origin) -> Result<Finished> {
        finish(result, origin, self).await
    }

    async fn prepare(&self, action: &Action, sealed: &Sealed) -> Result<Prepared> {
        let folder = self.store.work_folder()?;
        let root = folder.path().to_owned();
        let store = self.store.clone();
        let (inputs, lent, outputs) = (
            action.inputs.clone(),
            action.lent.clone(),
            action.outputs.clone(),
        );
        let own: Blobs = sealed.blobs.clone();
        tokio::task::spawn_blocking(move || {
            let mut sources: HashMap<Digest, &Source> = own.iter().map(|(k, v)| (*k, v)).collect();
            for folder in &lent {
                sources.extend(folder.blobs.iter().map(|(k, v)| (*k, v)));
            }
            let mut place = Place {
                store: &store,
                sources: &sources,
                folder: root.clone(),
            };
            inputs.visit(
                &|digest| sources.get(digest).map(|&source| source.clone()),
                &mut place,
            )?;
            for output in &outputs {
                if let Some(parent) = root.join(output).parent() {
                    make_folder(parent)?;
                }
            }
            anyhow::Ok(())
        })
        .await?
        .with_context(|| format!("failed to lay out the inputs of {}", action.label))?;

        let state = match &action.incremental {
            Some(unit) => {
                make_folder(&folder.path().join(INCREMENTAL))?;
                let (store, worktree) = (self.store.clone(), self.worktree.clone());
                let unit = unit.clone();
                let seeded = move || store.incremental(&worktree, &unit);
                Some(tokio::task::spawn_blocking(seeded).await??)
            }
            None => None,
        };
        let mut action = action.clone();
        if state.is_some() {
            action
                .arguments
                .push(format!("-Cincremental={ROOT}/{INCREMENTAL}"));
        }
        let command = self.sandbox.command(
            &action,
            folder.path(),
            state.as_deref().map(|state| (state, INCREMENTAL)),
        );
        Ok(Prepared { folder, command })
    }

    async fn collect(
        &self,
        action: &Action,
        digest: &Digest,
        root: &Path,
        ran: Ran,
    ) -> Result<Finished> {
        let store = self.store.clone();
        let (root, outputs) = (root.to_owned(), action.outputs.clone());
        let (exit_code, stdout, stderr) = (ran.exit_code, ran.stdout, ran.stderr);
        let mut result = tokio::task::spawn_blocking(move || {
            let mut result = reapi::ActionResult {
                exit_code,
                stdout_raw: stdout.into(),
                stderr_raw: stderr.into(),
                ..Default::default()
            };
            for output in outputs {
                let path = root.join(&output);
                let Ok(metadata) = std::fs::metadata(&path) else {
                    continue;
                };
                if metadata.is_dir() {
                    let tree = take_tree(&store, &path)?;
                    result.output_directories.push(reapi::OutputDirectory {
                        path: output,
                        tree_digest: Some(store.write(&tree.encode_to_vec())?.to_message()),
                        ..Default::default()
                    });
                } else {
                    let file = store.adopt(&path, metadata.permissions().mode() & 0o111 != 0)?;
                    result.output_files.push(reapi::OutputFile {
                        path: output,
                        digest: Some(file.digest.to_message()),
                        is_executable: file.executable,
                        ..Default::default()
                    });
                }
            }
            anyhow::Ok(result)
        })
        .await?
        .with_context(|| format!("failed to keep the outputs of {}", action.label))?;
        result.execution_metadata = None;
        if result.exit_code == 0 && action.devices == Devices::None {
            self.store.remember(digest, &result)?;
        }
        self.finish(result, Origin::Executed(ran.took)).await
    }
}

impl Blobbed for Local {
    async fn blob(&self, digest: &Digest) -> Result<Vec<u8>> {
        self.store
            .read(digest)
            .with_context(|| format!("the store lost {digest}"))
    }
}

fn send(ready: &mut Option<oneshot::Sender<Finished>>, finished: Finished) {
    if let Some(ready) = ready.take() {
        let _ = ready.send(finished);
    }
}

fn exit_code(status: std::process::ExitStatus) -> i32 {
    status
        .code()
        .unwrap_or_else(|| KILLED + status.signal().unwrap_or_default())
}

struct Place<'a> {
    store: &'a Store,
    sources: &'a HashMap<Digest, &'a Source>,
    folder: PathBuf,
}

impl Visitor for Place<'_> {
    fn enter(&mut self, folder: &str) -> Result<()> {
        self.folder.push(folder);
        make_folder(&self.folder)
    }

    fn leave(&mut self) {
        self.folder.pop();
    }

    fn file(&mut self, name: &str, file: &File) -> Result<()> {
        let target = self.folder.join(name);
        if self.store.has(file) {
            return self.store.lend(file, &target);
        }
        let source = self.sources.get(&file.digest).copied();
        match source {
            Some(source) => self.store.take_in(file, source)?,
            None => {
                let other = File {
                    executable: !file.executable,
                    ..*file
                };
                if !self.store.has(&other) {
                    return Err(anyhow!("the store lost {}, the input {name}", file.digest));
                }
                self.store
                    .take_in(file, &Source::File(self.store.blob_path(&other)))?;
            }
        }
        self.store.lend(file, &target)
    }
}

fn take_tree(kept: &Store, folder: &Path) -> Result<reapi::Tree> {
    let mut children = Vec::new();
    let root = take_folder(kept, folder, &mut children)?;
    Ok(reapi::Tree {
        root: Some(root),
        children,
    })
}

fn take_folder(
    kept: &Store,
    folder: &Path,
    children: &mut Vec<reapi::Directory>,
) -> Result<reapi::Directory> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(folder)?
        .map(|entry| Ok(entry?.path()))
        .collect::<Result<_>>()?;
    entries.sort();
    let mut directory = reapi::Directory::default();
    for path in entries {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .with_context(|| format!("{} is not UTF-8", path.display()))?
            .to_owned();
        let metadata = std::fs::metadata(&path)?;
        if metadata.is_dir() {
            let inner = take_folder(kept, &path, children)?;
            let digest = store(&inner, &mut Blobs::new());
            children.push(inner);
            directory.directories.push(reapi::DirectoryNode {
                name,
                digest: Some(digest.to_message()),
            });
        } else {
            let file = kept.adopt(&path, metadata.permissions().mode() & 0o111 != 0)?;
            directory.files.push(reapi::FileNode {
                name,
                digest: Some(file.digest.to_message()),
                is_executable: file.executable,
                node_properties: None,
            });
        }
    }
    Ok(directory)
}
