use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs::Metadata;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use rikka_sync::Mutex;
use tokio::process::Command;
use tokio::sync::watch;
use tokio::task::AbortHandle;

use crate::environment::Environment;
use crate::output_buffer::OutputBuffer;
use crate::shell::KillGroupOnDrop;
use crate::unseen;

const FLAKE: &str = "flake.nix";
const LOCK: &str = "flake.lock";
const NIX_FILES: &str = "*.nix";

const FOLDER: &str = ".rikka/develop";
const PROFILE: &str = "profile";
const GENERATION: (&str, &str) = ("profile-", "-link");

const FAILURE_BYTES: usize = 4 * 1024;
const RETRY: Duration = Duration::from_secs(60);

const SCRIPT: &str = r#"env -0
printf '\0'
for rikka_ade_variable in TMP TMPDIR TEMP TEMPDIR; do
    if [ -n "${!rikka_ade_variable+set}" ]; then
        declare "rikka_ade_saved_$rikka_ade_variable=${!rikka_ade_variable}"
    fi
done
rikka_ade_environment="$(nix print-dev-env --profile "$1")" || exit
eval "$rikka_ade_environment" >&2
if [ -n "${NIX_BUILD_TOP-}" ]; then
    for rikka_ade_variable in TMP TMPDIR TEMP TEMPDIR; do
        if [ "${!rikka_ade_variable-}" = "$NIX_BUILD_TOP" ]; then
            rikka_ade_saved="rikka_ade_saved_$rikka_ade_variable"
            if [ -n "${!rikka_ade_saved+set}" ]; then
                export "$rikka_ade_variable=${!rikka_ade_saved}"
            else
                unset "$rikka_ade_variable"
            fi
        fi
    done
    case "$NIX_BUILD_TOP" in
        */nix-shell.*) rm -rf -- "$NIX_BUILD_TOP" ;;
    esac
    unset NIX_BUILD_TOP
fi
env -0
"#;

static SHELLS: LazyLock<Mutex<HashMap<PathBuf, Arc<DevShell>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Clone, Debug)]
pub enum Entered {
    Developed(Arc<Environment>),
    Failed(Arc<str>),
}

#[derive(Debug)]
pub struct DevShell {
    root: PathBuf,
    current: Mutex<Option<Evaluation>>,
}

#[derive(Debug)]
struct Evaluation {
    stamp: Stamp,
    outcome: watch::Receiver<Option<Outcome>>,
    task: AbortHandle,
}

#[derive(Clone, Debug)]
enum Outcome {
    Developed(Arc<Environment>),
    Failed { reason: Arc<str>, at: Instant },
}

impl DevShell {
    #[must_use]
    pub fn of(root: &Path) -> Option<Arc<DevShell>> {
        if !root.join(FLAKE).is_file() {
            return None;
        }
        let mut shells = SHELLS.lock();
        let shell = shells.entry(root.to_owned()).or_insert_with(|| {
            Arc::new(DevShell {
                root: root.to_owned(),
                current: Mutex::new(None),
            })
        });
        Some(Arc::clone(shell))
    }

    pub async fn enter(&self) -> Entered {
        loop {
            let stamp = Stamp::read(&self.root).await;
            let mut outcome = self.evaluation(stamp);
            if let Ok(seen) = outcome.wait_for(Option::is_some).await
                && let Some(outcome) = &*seen
            {
                return outcome.entered();
            }
        }
    }

    fn evaluation(&self, stamp: Stamp) -> watch::Receiver<Option<Outcome>> {
        let mut current = self.current.lock();
        if let Some(evaluation) = current.as_ref().filter(|seen| seen.serves(&stamp)) {
            return evaluation.outcome.clone();
        }
        let evaluation = Evaluation::start(&self.root, stamp);
        let outcome = evaluation.outcome.clone();
        *current = Some(evaluation);
        outcome
    }
}

impl Evaluation {
    fn start(root: &Path, stamp: Stamp) -> Evaluation {
        let (sender, outcome) = watch::channel(None);
        let root = root.to_owned();
        let task = tokio::spawn(async move {
            let outcome = match evaluate(&root).await {
                Ok(environment) => Outcome::Developed(Arc::new(environment)),
                Err(reason) => Outcome::Failed {
                    reason: Arc::from(reason),
                    at: Instant::now(),
                },
            };
            sender.send_replace(Some(outcome));
        })
        .abort_handle();
        Evaluation {
            stamp,
            outcome,
            task,
        }
    }

    fn serves(&self, stamp: &Stamp) -> bool {
        if self.stamp != *stamp {
            return false;
        }
        let running = self.outcome.has_changed().is_ok();
        match &*self.outcome.borrow() {
            Some(Outcome::Developed(_)) => true,
            Some(Outcome::Failed { at, .. }) => at.elapsed() < RETRY,
            None => running,
        }
    }
}

impl Outcome {
    fn entered(&self) -> Entered {
        match self {
            Outcome::Developed(environment) => Entered::Developed(Arc::clone(environment)),
            Outcome::Failed { reason, .. } => Entered::Failed(Arc::clone(reason)),
        }
    }
}

impl Drop for Evaluation {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Stamp(Vec<(PathBuf, Option<Seen>)>);

#[derive(Debug, PartialEq, Eq)]
struct Seen {
    inode: u64,
    length: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}

impl Stamp {
    async fn read(root: &Path) -> Stamp {
        let mut files = tracked_nix_files(root).await.unwrap_or_default();
        files.extend([PathBuf::from(FLAKE), PathBuf::from(LOCK)]);
        files.sort();
        files.dedup();
        Stamp(
            files
                .into_iter()
                .map(|file| {
                    let seen = std::fs::metadata(root.join(&file))
                        .ok()
                        .map(|metadata| Seen::of(&metadata));
                    (file, seen)
                })
                .collect(),
        )
    }
}

impl Seen {
    fn of(metadata: &Metadata) -> Seen {
        Seen {
            inode: metadata.ino(),
            length: metadata.len(),
            modified: (metadata.mtime(), metadata.mtime_nsec()),
            changed: (metadata.ctime(), metadata.ctime_nsec()),
        }
    }
}

async fn tracked_nix_files(root: &Path) -> Option<Vec<PathBuf>> {
    let listed = Command::new("git")
        .args(["ls-files", "-z", "--", NIX_FILES])
        .current_dir(root)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output()
        .await
        .ok()?;
    listed.status.success().then(|| {
        listed
            .stdout
            .split(|byte| *byte == 0)
            .filter(|name| !name.is_empty())
            .map(|name| PathBuf::from(OsStr::from_bytes(name)))
            .collect()
    })
}

async fn evaluate(root: &Path) -> Result<Environment, String> {
    let folder = root.join(FOLDER);
    unseen::make(&folder).map_err(|error| format!("failed to prepare {FOLDER}: {error}"))?;

    let child = Command::new("bash")
        .args(["-lc", SCRIPT, "bash"])
        .arg(folder.join(PROFILE))
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()
        .map_err(|error| format!("bash could not be started: {error}"))?;
    let mut killing = KillGroupOnDrop::new(&child);
    let output = child.wait_with_output().await;
    killing.disarm();
    let output = output.map_err(|error| format!("failed to read the dev shell: {error}"))?;

    let environment = output
        .status
        .success()
        .then(|| Environment::from_dumps(&output.stdout))
        .flatten();
    match environment {
        Some(environment) => {
            prune_generations(&folder);
            Ok(environment)
        }
        None => Err(failure(&output.stderr)),
    }
}

fn failure(stderr: &[u8]) -> String {
    let mut buffer = OutputBuffer::new(FAILURE_BYTES);
    buffer.push(stderr);
    match buffer.summary(FAILURE_BYTES).trim_end() {
        "" => String::from("the dev shell ended before it was entered"),
        told => told.to_owned(),
    }
}

fn prune_generations(folder: &Path) {
    let current = std::fs::read_link(folder.join(PROFILE)).ok();
    let Ok(reading) = std::fs::read_dir(folder) else {
        return;
    };
    let (head, tail) = GENERATION;
    for entry in reading.flatten() {
        let name = entry.file_name();
        let is_generation = name
            .to_str()
            .is_some_and(|name| name.starts_with(head) && name.ends_with(tail));
        if !is_generation || current.as_deref() == Some(Path::new(&name)) {
            continue;
        }
        if let Err(error) = std::fs::remove_file(entry.path()) {
            tracing::warn!("failed to remove {}: {error}", entry.path().display());
        }
    }
}
