mod caller;

use std::collections::VecDeque;
use std::fmt;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use rikka_sync::Mutex;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::process::Command;
use tokio::task::JoinHandle;

use crate::asking::{PasswordAsk, Request, Response};
use crate::questions::Questions;
use crate::secret::Secret;

use caller::Caller;

pub(crate) const ASKPASS_SOCKET: &str = "RIKKA_ADE_ASKPASS";

const SUDO_ASKPASS: &str = "SUDO_ASKPASS";

const REMEMBERED: Duration = Duration::from_secs(5 * 60);

const PROMPT_BYTES: u64 = 1024;

const RECENT: usize = 32;

const ACCEPT_PAUSE: Duration = Duration::from_millis(200);

const ADMITTED: u8 = b'+';

const REFUSED: u8 = b'-';

const FOLDER: &str = "ade-askpass";

const FOLDER_MODE: u32 = 0o700;

static SOCKETS: AtomicU64 = AtomicU64::new(0);

#[derive(Clone)]
pub(crate) struct Askpass {
    inner: Arc<Inner>,
}

struct Inner {
    helper: PathBuf,
    questions: Questions,
    listening: Mutex<Option<Listening>>,
    memory: Mutex<Memory>,
}

struct Listening {
    socket: PathBuf,
    serving: JoinHandle<()>,
}

#[derive(Default)]
struct Memory {
    remembered: Option<Remembered>,
    asked_by: VecDeque<u32>,
}

struct Remembered {
    password: Secret,
    until: Instant,
}

impl Askpass {
    pub(crate) fn new(helper: &Path, questions: Questions) -> Option<Askpass> {
        let helper = match std::fs::canonicalize(helper) {
            Ok(helper) => helper,
            Err(error) => {
                tracing::warn!(
                    "sudo cannot ask for passwords: {} is missing: {error}",
                    helper.display()
                );
                return None;
            }
        };
        Some(Askpass {
            inner: Arc::new(Inner {
                helper,
                questions,
                listening: Mutex::new(None),
                memory: Mutex::new(Memory::default()),
            }),
        })
    }

    pub(crate) fn apply(&self, command: &mut Command) {
        match self.socket() {
            Ok(socket) => {
                command
                    .env(SUDO_ASKPASS, &self.inner.helper)
                    .env(ASKPASS_SOCKET, socket);
            }
            Err(error) => tracing::warn!("sudo cannot ask for passwords: {error}"),
        }
    }

    fn socket(&self) -> std::io::Result<PathBuf> {
        let mut listening = self.inner.listening.lock();
        if let Some(listening) = listening.as_ref() {
            return Ok(listening.socket.clone());
        }
        let folder = folder()?;
        let socket = folder.join(format!(
            "{}-{}.sock",
            std::process::id(),
            SOCKETS.fetch_add(1, Ordering::Relaxed)
        ));
        let _stale = std::fs::remove_file(&socket);
        let listener = UnixListener::bind(&socket)?;
        let serving = tokio::spawn(serve(listener, Arc::downgrade(&self.inner)));
        *listening = Some(Listening {
            socket: socket.clone(),
            serving,
        });
        Ok(socket)
    }
}

fn folder() -> std::io::Result<PathBuf> {
    let runtime = rikka_dirs::Paths::resolve()
        .ok()
        .and_then(|paths| paths.runtime_dir().map(Path::to_path_buf))
        .ok_or_else(|| std::io::Error::other("there is no runtime folder"))?;
    let folder = runtime.join(FOLDER);
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(FOLDER_MODE)
        .create(&folder)?;
    Ok(folder)
}

async fn serve(listener: UnixListener, inner: Weak<Inner>) {
    loop {
        let stream = match listener.accept().await {
            Ok((stream, _)) => stream,
            Err(error) => {
                tracing::warn!("failed to accept a password request: {error}");
                tokio::time::sleep(ACCEPT_PAUSE).await;
                continue;
            }
        };
        let Some(inner) = inner.upgrade() else {
            return;
        };
        tokio::spawn(async move {
            if let Err(refusal) = inner.answer(stream).await {
                tracing::warn!("refused a password request: {refusal}");
            }
        });
    }
}

impl Inner {
    async fn answer(&self, mut stream: UnixStream) -> Result<(), String> {
        let prompt = read_prompt(&mut stream).await?;
        let caller = match self.admit(&stream).await {
            Ok(caller) => caller,
            Err(refusal) => {
                let mut verdict = vec![REFUSED];
                verdict.extend_from_slice(refusal.as_bytes());
                return match send(&mut stream, &verdict).await {
                    Ok(()) => Err(refusal),
                    Err(error) => Err(format!("{refusal}; {error}")),
                };
            }
        };
        stream
            .write_all(&[ADMITTED])
            .await
            .map_err(|error| format!("failed to admit the helper: {error}"))?;

        if let Some(password) = self.recall(caller.sudo) {
            return reply(&mut stream, &password).await;
        }

        let retry = self.memory.lock().asked_by.contains(&caller.sudo);
        let ask = PasswordAsk::new(caller.command, caller.folder, prompt, retry);
        let mut waiting = self.questions.put(Request::Password(ask));
        let mut probe = [0u8; 1];
        let response = tokio::select! {
            response = waiting.answer() => response,
            _ = stream.read(&mut probe) => return Ok(()),
        };
        match response {
            Some(Response::Password { password, remember }) => {
                self.asked(caller.sudo, remember.then(|| password.clone()));
                reply(&mut stream, &password).await
            }
            _ => Ok(()),
        }
    }

    async fn admit(&self, stream: &UnixStream) -> Result<Caller, String> {
        let pid = stream
            .peer_cred()
            .map_err(|error| format!("failed to identify the caller: {error}"))?
            .pid()
            .and_then(|pid| u32::try_from(pid).ok())
            .ok_or("the caller has no process id")?;
        let helper = self.helper.clone();
        tokio::task::spawn_blocking(move || Caller::inspect(pid, &helper))
            .await
            .map_err(|error| format!("failed to inspect the caller: {error}"))?
    }

    fn recall(&self, sudo: u32) -> Option<Secret> {
        let mut memory = self.memory.lock();
        let now = Instant::now();
        let usable = !memory.asked_by.contains(&sudo)
            && memory
                .remembered
                .as_ref()
                .is_some_and(|remembered| remembered.until > now);
        if !usable {
            memory.remembered = None;
            return None;
        }
        let remembered = memory.remembered.as_mut()?;
        remembered.until = now + REMEMBERED;
        let password = remembered.password.clone();
        remember_asker(&mut memory.asked_by, sudo);
        Some(password)
    }

    fn asked(&self, sudo: u32, remembered: Option<Secret>) {
        let mut memory = self.memory.lock();
        remember_asker(&mut memory.asked_by, sudo);
        memory.remembered = remembered.map(|password| Remembered {
            password,
            until: Instant::now() + REMEMBERED,
        });
    }
}

fn remember_asker(asked_by: &mut VecDeque<u32>, sudo: u32) {
    if asked_by.len() == RECENT {
        asked_by.pop_front();
    }
    asked_by.push_back(sudo);
}

async fn read_prompt(stream: &mut UnixStream) -> Result<String, String> {
    let mut line = String::new();
    BufReader::new(stream.take(PROMPT_BYTES))
        .read_line(&mut line)
        .await
        .map_err(|error| format!("failed to read the prompt: {error}"))?;
    Ok(line.trim().to_owned())
}

async fn reply(stream: &mut UnixStream, password: &Secret) -> Result<(), String> {
    let mut answer = zeroize::Zeroizing::new(password.expose().as_bytes().to_vec());
    answer.push(b'\n');
    send(stream, &answer)
        .await
        .map_err(|error| format!("failed to hand the password over: {error}"))
}

async fn send(stream: &mut UnixStream, bytes: &[u8]) -> Result<(), String> {
    stream
        .write_all(bytes)
        .await
        .map_err(|error| error.to_string())?;
    stream.shutdown().await.map_err(|error| error.to_string())
}

impl Drop for Listening {
    fn drop(&mut self) {
        self.serving.abort();
        let _gone = std::fs::remove_file(&self.socket);
    }
}

impl fmt::Debug for Askpass {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Askpass")
            .field("helper", &self.inner.helper)
            .finish_non_exhaustive()
    }
}
