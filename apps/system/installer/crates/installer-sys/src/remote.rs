use std::{
    io::{self, BufRead, BufReader, BufWriter, Write},
    process::{Child, ChildStdin, ChildStdout, Stdio},
    sync::Mutex,
};

use base64::{Engine, engine::general_purpose::STANDARD};
use installer_core::Secret;
use serde::{Deserialize, Serialize};

use crate::{
    command::{Command, Output},
    error::{Error, Result},
    host::{Host, Mode},
};

pub const SERVE_FLAG: &str = "--serve";

#[derive(Serialize, Deserialize)]
#[serde(tag = "call", rename_all = "kebab-case")]
enum Call {
    Execute {
        command: Order,
    },
    Capture {
        command: Order,
    },
    Exists {
        path: String,
    },
    Read {
        path: String,
    },
    ReadBytes {
        path: String,
    },
    Write {
        path: String,
        contents: String,
        mode: u32,
    },
    Mkdir {
        path: String,
        mode: u32,
    },
    Which {
        tool: String,
    },
    Euid,
    Mode,
}

#[derive(Serialize, Deserialize)]
struct Order {
    program: String,
    args: Vec<String>,
    stdin: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "reply", rename_all = "kebab-case")]
enum Reply {
    Line {
        text: String,
    },
    Output {
        status: i32,
        stdout: String,
        stderr: String,
    },
    Text {
        text: String,
    },
    Bytes {
        base64: String,
    },
    Flag {
        value: bool,
    },
    Number {
        value: u32,
    },
    Mode {
        mode: WireMode,
    },
    Done,
    Refused {
        refusal: Refusal,
    },
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum WireMode {
    Live,
    DryRun,
    Demo,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
enum Refusal {
    Spawn {
        program: String,
        message: String,
    },
    Failed {
        command: String,
        status: i32,
        stderr: String,
    },
    Io {
        path: String,
        message: String,
    },
    Other {
        message: String,
    },
}

impl From<&Command> for Order {
    fn from(command: &Command) -> Self {
        Order {
            program: command.program.clone(),
            args: command.args.clone(),
            stdin: command
                .stdin
                .as_ref()
                .map(|secret| secret.as_str().to_owned()),
        }
    }
}

impl From<Order> for Command {
    fn from(order: Order) -> Self {
        Command {
            program: order.program,
            args: order.args,
            stdin: order.stdin.as_deref().map(Secret::from),
        }
    }
}

impl From<Mode> for WireMode {
    fn from(mode: Mode) -> Self {
        match mode {
            Mode::Live => WireMode::Live,
            Mode::DryRun => WireMode::DryRun,
            Mode::Demo => WireMode::Demo,
        }
    }
}

impl From<WireMode> for Mode {
    fn from(mode: WireMode) -> Self {
        match mode {
            WireMode::Live => Mode::Live,
            WireMode::DryRun => Mode::DryRun,
            WireMode::Demo => Mode::Demo,
        }
    }
}

impl From<Error> for Refusal {
    fn from(error: Error) -> Self {
        match error {
            Error::Spawn { program, source } => Refusal::Spawn {
                program,
                message: source.to_string(),
            },
            Error::Failed {
                command,
                status,
                stderr,
            } => Refusal::Failed {
                command,
                status,
                stderr,
            },
            Error::Io { path, source } => Refusal::Io {
                path,
                message: source.to_string(),
            },
            other => Refusal::Other {
                message: other.to_string(),
            },
        }
    }
}

impl From<Refusal> for Error {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::Spawn { program, message } => Error::Spawn {
                program,
                source: io::Error::other(message),
            },
            Refusal::Failed {
                command,
                status,
                stderr,
            } => Error::Failed {
                command,
                status,
                stderr,
            },
            Refusal::Io { path, message } => Error::Io {
                path,
                source: io::Error::other(message),
            },
            Refusal::Other { message } => Error::Helper(message),
        }
    }
}

pub fn serve(host: &dyn Host, input: impl io::Read, output: impl io::Write) -> io::Result<()> {
    let mut output = BufWriter::new(output);
    for line in BufReader::new(input).lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let call: Call = serde_json::from_str(&line).map_err(io::Error::other)?;
        answer(host, call, &mut output)?;
        output.flush()?;
    }
    Ok(())
}

fn answer(host: &dyn Host, call: Call, output: &mut impl io::Write) -> io::Result<()> {
    let reply = match call {
        Call::Execute { command } => {
            let mut sent = Ok(());
            let executed = host.execute(&command.into(), &mut |line| {
                if sent.is_ok() {
                    sent = send(
                        output,
                        &Reply::Line {
                            text: line.to_owned(),
                        },
                    );
                }
            });
            sent?;
            refused(executed.map(|ran| Reply::Output {
                status: ran.status,
                stdout: ran.stdout,
                stderr: ran.stderr,
            }))
        }
        Call::Capture { command } => refused(
            host.capture(&command.into())
                .map(|text| Reply::Text { text }),
        ),
        Call::Exists { path } => Reply::Flag {
            value: host.exists(&path),
        },
        Call::Read { path } => refused(host.read(&path).map(|text| Reply::Text { text })),
        Call::ReadBytes { path } => refused(host.read_bytes(&path).map(|bytes| Reply::Bytes {
            base64: STANDARD.encode(bytes),
        })),
        Call::Write {
            path,
            contents,
            mode,
        } => refused(host.write(&path, &contents, mode).map(|()| Reply::Done)),
        Call::Mkdir { path, mode } => refused(host.mkdir(&path, mode).map(|()| Reply::Done)),
        Call::Which { tool } => Reply::Flag {
            value: host.which(&tool),
        },
        Call::Euid => Reply::Number { value: host.euid() },
        Call::Mode => Reply::Mode {
            mode: host.mode().into(),
        },
    };
    send(output, &reply)
}

fn refused(result: Result<Reply>) -> Reply {
    result.unwrap_or_else(|error| Reply::Refused {
        refusal: error.into(),
    })
}

fn send(output: &mut impl io::Write, reply: &Reply) -> io::Result<()> {
    serde_json::to_writer(&mut *output, reply).map_err(io::Error::other)?;
    output.write_all(b"\n")
}

pub struct RemoteHost {
    link: Mutex<Link>,
    mode: Mode,
    helper: Option<Child>,
}

struct Link {
    sender: Box<dyn io::Write + Send>,
    receiver: Box<dyn BufRead + Send>,
}

impl std::fmt::Debug for RemoteHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RemoteHost").finish_non_exhaustive()
    }
}

impl RemoteHost {
    pub fn over(
        sender: impl io::Write + Send + 'static,
        receiver: impl io::Read + Send + 'static,
    ) -> Result<Self> {
        let mut host = RemoteHost {
            link: Mutex::new(Link {
                sender: Box::new(sender),
                receiver: Box::new(BufReader::new(receiver)),
            }),
            mode: Mode::Live,
            helper: None,
        };
        host.mode = match host.ask(&Call::Mode)? {
            Reply::Mode { mode } => mode.into(),
            _ => return Err(unexpected()),
        };
        Ok(host)
    }

    pub fn elevated(program: &str) -> Result<Self> {
        let mut child = std::process::Command::new("sudo")
            .args(["--non-interactive", "--", program, SERVE_FLAG])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|source| Error::Spawn {
                program: "sudo".to_owned(),
                source,
            })?;
        let sender: ChildStdin = child.stdin.take().ok_or_else(unpiped)?;
        let receiver: ChildStdout = child.stdout.take().ok_or_else(unpiped)?;
        let mut host = RemoteHost::over(sender, receiver)?;
        host.helper = Some(child);
        Ok(host)
    }

    fn call(&self, call: &Call, on_line: &mut dyn FnMut(&str)) -> Result<Reply> {
        let mut link = self
            .link
            .lock()
            .map_err(|_| Error::Helper("the helper connection was poisoned".to_owned()))?;
        let lost = |error: io::Error| Error::Helper(format!("lost the helper: {error}"));
        serde_json::to_writer(&mut link.sender, call)
            .map_err(|error| Error::Helper(error.to_string()))?;
        link.sender.write_all(b"\n").map_err(lost)?;
        link.sender.flush().map_err(lost)?;
        loop {
            let mut line = String::new();
            if link.receiver.read_line(&mut line).map_err(lost)? == 0 {
                return Err(Error::Helper("the helper exited".to_owned()));
            }
            match serde_json::from_str(&line).map_err(|error| Error::Helper(error.to_string()))? {
                Reply::Line { text } => on_line(&text),
                Reply::Refused { refusal } => return Err(refusal.into()),
                reply => return Ok(reply),
            }
        }
    }

    fn ask(&self, call: &Call) -> Result<Reply> {
        self.call(call, &mut |_| {})
    }

    fn answer_or(&self, call: &Call, unanswered: Reply) -> Reply {
        self.ask(call).unwrap_or_else(|error| {
            tracing::warn!("the installer helper did not answer: {error}");
            unanswered
        })
    }
}

impl Drop for RemoteHost {
    fn drop(&mut self) {
        let Some(mut helper) = self.helper.take() else {
            return;
        };
        if let Ok(mut link) = self.link.lock() {
            link.sender = Box::new(io::sink());
        }
        if let Err(error) = helper.wait() {
            tracing::warn!("failed to reap the installer helper: {error}");
        }
    }
}

fn unpiped() -> Error {
    Error::Helper("the helper's pipes were not set up".to_owned())
}

fn unexpected() -> Error {
    Error::Helper("the helper answered out of turn".to_owned())
}

impl Host for RemoteHost {
    fn execute(&self, command: &Command, on_line: &mut dyn FnMut(&str)) -> Result<Output> {
        match self.call(
            &Call::Execute {
                command: command.into(),
            },
            on_line,
        )? {
            Reply::Output {
                status,
                stdout,
                stderr,
            } => Ok(Output {
                status,
                stdout,
                stderr,
            }),
            _ => Err(unexpected()),
        }
    }

    fn capture(&self, command: &Command) -> Result<String> {
        match self.ask(&Call::Capture {
            command: command.into(),
        })? {
            Reply::Text { text } => Ok(text),
            _ => Err(unexpected()),
        }
    }

    fn exists(&self, path: &str) -> bool {
        let call = Call::Exists {
            path: path.to_owned(),
        };
        matches!(
            self.answer_or(&call, Reply::Flag { value: false }),
            Reply::Flag { value: true }
        )
    }

    fn read(&self, path: &str) -> Result<String> {
        match self.ask(&Call::Read {
            path: path.to_owned(),
        })? {
            Reply::Text { text } => Ok(text),
            _ => Err(unexpected()),
        }
    }

    fn read_bytes(&self, path: &str) -> Result<Vec<u8>> {
        match self.ask(&Call::ReadBytes {
            path: path.to_owned(),
        })? {
            Reply::Bytes { base64 } => STANDARD
                .decode(base64)
                .map_err(|error| Error::Helper(error.to_string())),
            _ => Err(unexpected()),
        }
    }

    fn write(&self, path: &str, contents: &str, mode: u32) -> Result<()> {
        match self.ask(&Call::Write {
            path: path.to_owned(),
            contents: contents.to_owned(),
            mode,
        })? {
            Reply::Done => Ok(()),
            _ => Err(unexpected()),
        }
    }

    fn mkdir(&self, path: &str, mode: u32) -> Result<()> {
        match self.ask(&Call::Mkdir {
            path: path.to_owned(),
            mode,
        })? {
            Reply::Done => Ok(()),
            _ => Err(unexpected()),
        }
    }

    fn which(&self, tool: &str) -> bool {
        let call = Call::Which {
            tool: tool.to_owned(),
        };
        matches!(
            self.answer_or(&call, Reply::Flag { value: false }),
            Reply::Flag { value: true }
        )
    }

    fn euid(&self) -> u32 {
        match self.answer_or(&Call::Euid, Reply::Number { value: u32::MAX }) {
            Reply::Number { value } => value,
            _ => u32::MAX,
        }
    }

    fn mode(&self) -> Mode {
        self.mode
    }
}
