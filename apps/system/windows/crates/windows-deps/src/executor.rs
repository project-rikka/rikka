use std::fmt;
use std::path::PathBuf;

use rikka_net::CancelToken;

use crate::dependency::DllOverride;

pub type ExecutorError = Box<dyn std::error::Error + Send + Sync>;

pub trait Executor {
    fn run(
        &mut self,
        invocation: &Invocation,
        cancel: &CancelToken,
    ) -> Result<ExitCode, ExecutorError>;

    fn shut_down(&mut self) -> Result<(), ExecutorError>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Program {
    Windows(String),
    Host(PathBuf),
}

impl fmt::Display for Program {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Program::Windows(path) => formatter.write_str(path),
            Program::Host(path) => write!(formatter, "{}", path.display()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invocation {
    pub program: Program,
    pub arguments: Vec<String>,
    pub dll_overrides: Vec<DllOverride>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ExitCode(pub u32);

impl ExitCode {
    pub const SUCCESS: ExitCode = ExitCode(0);

    const HOST_STATUS_MASK: u32 = 0xFF;

    #[must_use]
    pub fn is_one_of(self, accepted: &[u32]) -> bool {
        accepted.iter().any(|&code| {
            code == self.0
                || (self.0 <= Self::HOST_STATUS_MASK && code & Self::HOST_STATUS_MASK == self.0)
        })
    }
}
