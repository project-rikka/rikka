use rikka_nt_abi::{Guid, NtStatus};

use crate::cpu::User;
use crate::foreign::Foreign;
use crate::objects::Name;
use crate::session::Session;
use crate::user_calls::UserCalls;

const HOST_RUNS: &str = "\\Sessions\\1\\BaseNamedObjects\\SIHostShutdownEvent";
const BUILDER: Guid = Guid::new("c71c41f1-ddad-42dc-a8fc-f5bfc61df957");
const I_BUILDER: Guid = Guid::new("1c56b3e4-e6ea-4ced-8a74-73b72c6bd435");
const IMMERSIVE_SHELL: Guid = Guid::new("c2f03a33-21f5-47fa-b4bb-156362a2f239");
const I_SERVICE_PROVIDER: Guid = Guid::new("6d5140c1-7436-11ce-8034-00aa006009fa");
const HOOK_SERVICE: Guid = Guid::new("4624bd39-5fc3-44a8-a809-163a836e9031");
const I_HOOK_SERVICE: Guid = Guid::new("914d9b3a-5e53-4e14-bbba-46062acb35a4");
const CREATE_CONTROLLER: usize = 3;
const START: usize = 3;
const QUERY_SERVICE: usize = 3;
const POST_SHELL_HOOK_MESSAGE: usize = 5;

/// The part of the shell that shows apps.
#[derive(Debug)]
pub struct AppShell {
    hooks: Foreign,
    news: u32,
}

impl AppShell {
    /// Starts it on the calling thread, which has to own the shell window, and
    /// has `task_manager` told of windows, whose messages are to be given to
    /// [`Self::hear`].
    ///
    /// # Errors
    ///
    /// Fails when Windows refuses a part of it.
    pub fn start(task_manager: u64) -> Result<Self, NtStatus> {
        let calls = UserCalls::new()?;
        let windows = calls.load("user32.dll")?;
        let com = calls.load("ole32.dll")?;
        calls.request(com, "OleInitialize", &[0])?;
        let builder = calls.instance(&BUILDER, &I_BUILDER)?;
        let controller = calls.space(8)?;
        builder.request(CREATE_CONTROLLER, &[controller])?;
        let controller = Foreign::adopt(User::new(controller).read()?);
        controller.request(START, &[])?;
        let hooks = hook_service(&calls)?;
        let name = calls.text("SHELLHOOK")?;
        let news = calls.expect(windows, "RegisterWindowMessageW", &[name])? as u32;
        calls.expect(windows, "SetTaskmanWindow", &[task_manager])?;
        calls.expect(windows, "RegisterShellHookWindow", &[task_manager])?;
        Ok(Self { hooks, news })
    }

    /// Takes a message of the task manager's window, and says whether it was
    /// about another window.
    pub fn hear(&self, number: u32, kind: u64, about: u64) -> bool {
        let is_news = number == self.news;
        if is_news && let Err(status) = self.hooks.request(POST_SHELL_HOOK_MESSAGE, &[kind, about])
        {
            tracing::debug!(%status, kind, about, "shell of apps refuses news");
        }
        is_news
    }
}

fn hook_service(calls: &UserCalls) -> Result<Foreign, NtStatus> {
    let provider = calls.instance(&IMMERSIVE_SHELL, &I_SERVICE_PROVIDER)?;
    let service = calls.space(8)?;
    let arguments = [
        calls.bytes(&HOOK_SERVICE.0)?,
        calls.bytes(&I_HOOK_SERVICE.0)?,
        service,
    ];
    provider.request(QUERY_SERVICE, &arguments)?;
    provider.release();
    User::new(service).read().map(Foreign::adopt)
}

pub(crate) fn wait_for_host() -> Result<(), NtStatus> {
    let session = Session::current();
    let host_runs = Name::absolute(HOST_RUNS);
    session
        .parts
        .wait_for(|| session.namespace.open(&host_runs).ok())
        .map(drop)
        .ok_or(NtStatus::TIMEOUT)
}
