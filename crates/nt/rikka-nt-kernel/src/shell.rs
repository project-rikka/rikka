use rikka_nt_abi::{Guid, NtStatus};

use crate::cpu::{User, call_function};
use crate::foreign::Foreign;
use crate::objects::Name;
use crate::session::Session;
use crate::user_calls::{Library, UserCalls};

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

pub(crate) fn host() -> u32 {
    match run() {
        Ok(()) => NtStatus::SUCCESS.0,
        Err(status) => {
            tracing::error!(%status, "failed to run shell of apps");
            status.0
        }
    }
}

fn run() -> Result<(), NtStatus> {
    let session = Session::current();
    let host_runs = Name::absolute(HOST_RUNS);
    session
        .parts
        .wait_for(|| session.namespace.open(&host_runs).ok())
        .ok_or(NtStatus::TIMEOUT)?;
    let calls = UserCalls::new()?;
    let windows = calls.load("user32.dll")?;
    let com = calls.load("ole32.dll")?;
    calls.request(com, "OleInitialize", &[0])?;
    let shell = make_window(&calls, windows, "Program Manager")?;
    calls.expect(windows, "SetShellWindow", &[shell])?;
    let builder = calls.instance(&BUILDER, &I_BUILDER)?;
    let controller = calls.space(8)?;
    builder.request(CREATE_CONTROLLER, &[controller])?;
    let controller = Foreign::adopt(User::new(controller).read()?);
    controller.request(START, &[])?;
    let hooks = hook_service(&calls)?;
    let task_manager = make_window(&calls, windows, "Task Switching")?;
    calls.expect(windows, "SetTaskmanWindow", &[task_manager])?;
    calls.expect(windows, "RegisterShellHookWindow", &[task_manager])?;
    dispatch_messages(&calls, windows, task_manager, &hooks)
}

fn make_window(calls: &UserCalls, windows: Library, title: &str) -> Result<u64, NtStatus> {
    const TOOL_WINDOW: u64 = 0x80;
    const POPUP: u64 = 0x8000_0000;
    let (class, title) = (calls.text("Static")?, calls.text(title)?);
    let arguments = [TOOL_WINDOW, class, title, POPUP, 0, 0, 0, 0, 0, 0, 0, 0];
    calls.expect(windows, "CreateWindowExW", &arguments)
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

fn dispatch_messages(
    calls: &UserCalls,
    windows: Library,
    task_manager: u64,
    hooks: &Foreign,
) -> Result<(), NtStatus> {
    const MESSAGE_WORDS: usize = 6;
    let news = calls.expect(
        windows,
        "RegisterWindowMessageW",
        &[calls.text("SHELLHOOK")?],
    )?;
    let message = calls.space(MESSAGE_WORDS * size_of::<u64>())?;
    let [next, translate, dispatch] = [
        calls.address(windows, "GetMessageW")?,
        calls.address(windows, "TranslateMessage")?,
        calls.address(windows, "DispatchMessageW")?,
    ];
    while call_function(next, &[message, 0, 0, 0])? as i32 > 0 {
        let [window, number, kind, about, ..] =
            User::<[u64; MESSAGE_WORDS]>::new(message).read()?;
        if window == task_manager && number as u32 == news as u32 {
            hooks.request(POST_SHELL_HOOK_MESSAGE, &[kind, about]).ok();
            continue;
        }
        call_function(translate, &[message])?;
        call_function(dispatch, &[message])?;
    }
    Ok(())
}
