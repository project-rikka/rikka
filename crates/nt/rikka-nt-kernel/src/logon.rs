use std::fs;
use std::io;
use std::sync::Arc;
use std::time::Duration;

use rikka_nt_abi::{Handle, NtStatus};
use rikka_nt_shared::{Condvar, Mutex};

use crate::Error;
use crate::cpu::User;
use crate::objects::Object;
use crate::process::Process;
use crate::security::{PERSON_SESSION, Sid, Token, unique_id};
use crate::session::{Session, meet_for_person, run_part};
use crate::shell;
use crate::text::to_utf16_bytes;
use crate::user_calls::{Library, UserCalls};
use crate::volume::Volume;

const LIMIT: Duration = Duration::from_secs(30);
const AUTHORITY_PORT: &str = "\\LsaAuthenticationPort";
const ACCOUNTS_READY: &str = "\\SAM_SERVICE_STARTED";
const ACCOUNT_FILE: &str = "person.sid";

#[derive(Debug, Default)]
enum State {
    #[default]
    Unasked,
    Underway,
    Done(Arc<Object>),
    Failed,
}

#[derive(Debug, Default)]
pub(crate) struct Logon {
    state: Mutex<State>,
    changed: Condvar,
    is_introduced: Mutex<bool>,
    introduced: Condvar,
}

impl Logon {
    pub(crate) fn id(&self) -> Option<u64> {
        match &*self.state.lock() {
            State::Done(token) => token.expect::<Token>().ok().map(Token::logon),
            _ => None,
        }
    }

    pub(crate) fn token(&self) -> Option<Arc<Object>> {
        match &*self.state.lock() {
            State::Done(token) => Some(token.clone()),
            _ => None,
        }
    }

    pub(crate) fn ensure(&self, start: impl FnOnce() -> Result<(), NtStatus>) {
        let mut state = self.state.lock();
        if matches!(*state, State::Unasked) {
            *state = State::Underway;
            drop(state);
            if let Err(status) = start() {
                tracing::error!(%status, "failed to start logon");
                self.finish(State::Failed);
            }
            state = self.state.lock();
        }
        let is_underway = |state: &mut State| matches!(state, State::Underway);
        let (_, waited) = self.changed.wait_timeout_while(state, LIMIT, is_underway);
        if waited.timed_out() {
            tracing::error!("logon takes too long");
        }
    }

    pub(crate) fn finish_introduction(&self) {
        *self.is_introduced.lock() = true;
        self.introduced.notify_all();
    }

    pub(crate) fn wait_for_introduction(&self) {
        let is_introduced = self.is_introduced.lock();
        let waiting = |is_introduced: &mut bool| !*is_introduced;
        let (_, waited) = self
            .introduced
            .wait_timeout_while(is_introduced, LIMIT, waiting);
        if waited.timed_out() {
            tracing::error!("introduction of person takes too long");
        }
    }

    fn finish(&self, state: State) {
        *self.state.lock() = state;
        self.changed.notify_all();
    }
}

pub(crate) fn known_account(volume: &Volume) -> Option<Sid> {
    let path = volume.resolve(ACCOUNT_FILE);
    let text = fs::read_to_string(path).ok()?;
    Sid::parse(text.trim())
}

fn remember_account(account: &Sid) -> io::Result<()> {
    let path = Session::current().volume.resolve(ACCOUNT_FILE);
    fs::write(path, account.to_text())
}

pub(crate) fn log_on() -> u32 {
    let session = Session::current();
    session.parts.start_for(AUTHORITY_PORT);
    let token = UserCalls::new().and_then(|calls| token_of_logon(&calls));
    let (state, status) = match token {
        Ok(token) => (State::Done(token), NtStatus::SUCCESS),
        Err(status) => {
            tracing::error!(%status, "failed to log on");
            (State::Failed, status)
        }
    };
    session.logon.finish(state);
    status.0
}

pub(crate) fn announce() -> u32 {
    const ALL_ACCESS: u32 = 0xf_01ff;
    tell_manager("UMgrInformUserLogon", |_, token| {
        let handles = &Process::current().handles;
        Ok(handles.insert(token, ALL_ACCESS, false).0)
    })
}

pub(crate) fn start_shell() -> u32 {
    const ALL_ACCESS: u32 = 0x1f_ffff;
    let status = tell_manager("UMgrLaunchShellInfrastructureHost", |calls, token| {
        calls.bytes(&token.expect::<Token>()?.user().to_bytes())
    });
    if !NtStatus(status).is_success() {
        return status;
    }
    tell_manager("UMgrSetShellInformation", |_, _| {
        let shell = Arc::new(Object::Process(meet_for_person(shell::host)?));
        let handles = &Process::current().handles;
        Ok(handles.insert(shell, ALL_ACCESS, false).0)
    })
}

fn tell_manager(
    news: &str,
    about: impl FnOnce(&UserCalls, Arc<Object>) -> Result<u64, NtStatus>,
) -> u32 {
    let logon = &Session::current().logon;
    logon.ensure(|| run_part(None, Some(log_on)));
    let told = logon
        .token()
        .ok_or(NtStatus::NO_SUCH_LOGON_SESSION)
        .and_then(|token| {
            let calls = UserCalls::new()?;
            let manager = calls.load("usermgrcli.dll")?;
            calls.call(manager, news, &[about(&calls, token)?])
        });
    match told.map(|answer| answer as u32 as i32) {
        Ok(0..) => NtStatus::SUCCESS.0,
        Ok(error) => {
            tracing::error!(news, "manager of users refuses: {error:#x}");
            NtStatus::UNSUCCESSFUL.0
        }
        Err(status) => {
            tracing::error!(news, %status, "failed to tell manager of users");
            status.0
        }
    }
}

pub(crate) fn set_up() -> u32 {
    let session = Session::current();
    session.parts.start_for(AUTHORITY_PORT);
    let account = session
        .parts
        .wait_for_signal(ACCOUNTS_READY)
        .and_then(|()| UserCalls::new())
        .and_then(|calls| {
            join_workgroup(&calls)?;
            create_account(&calls)
        });
    let admitted = account
        .map_err(Error::from)
        .and_then(|account| Ok(remember_account(&account)?));
    match admitted {
        Ok(()) => NtStatus::SUCCESS.0,
        Err(error) => {
            tracing::error!("failed to set up account: {error}");
            NtStatus::UNSUCCESSFUL.0
        }
    }
}

fn join_workgroup(calls: &UserCalls) -> Result<(), NtStatus> {
    const WORKGROUP: &str = "WORKGROUP";
    const PRIMARY_DOMAIN: u64 = 3;
    const ALL_ACCESS: u64 = 0xf_0fff;
    const ATTRIBUTES_LEN: usize = 0x30;
    let authority = calls.load("sechost.dll")?;
    let (attributes, policy) = (calls.space(ATTRIBUTES_LEN)?, calls.space(8)?);
    let arguments = [0, attributes, ALL_ACCESS, policy];
    calls.try_call(authority, "LsaOpenPolicy", &arguments)?;
    let policy = User::<u64>::new(policy).read()?;
    let [len, name] = calls.unicode_string(WORKGROUP)?;
    let domain = calls.words(&[len, name, 0])?;
    let arguments = [policy, PRIMARY_DOMAIN, domain];
    calls.try_call(authority, "LsaSetInformationPolicy", &arguments)?;
    calls.try_call(authority, "LsaClose", &[policy])
}

fn create_account(calls: &UserCalls) -> Result<Sid, NtStatus> {
    const VERSION: u64 = 1;
    const ORDINARY_USER: u64 = 1;
    const FLAGS: u64 = 0x1 | 0x20 | 0x200 | 0x1_0000;
    const EXISTS: u64 = 2224;
    let accounts = calls.load("samcli.dll")?;
    let name = calls.text(&Session::current().profile.name)?;
    let empty = calls.text("")?;
    let description = calls.words(&[name, empty, ORDINARY_USER << 32, empty, empty, FLAGS, 0])?;
    let made = calls.call(accounts, "NetUserAdd", &[0, VERSION, description, 0])?;
    if made != 0 && made != EXISTS {
        tracing::error!(error = made, "failed to create account");
        return Err(NtStatus::UNSUCCESSFUL);
    }
    let member = calls.words(&[name])?;
    let group = calls.text(&administrators(calls)?)?;
    let arguments = [0, group, 3, member, 1];
    let joined = calls.call(accounts, "NetLocalGroupAddMembers", &arguments)?;
    if joined != 0 {
        tracing::warn!(error = joined, "failed to make person an administrator");
    }
    account_of(calls, accounts, name)
}

fn account_of(calls: &UserCalls, accounts: Library, name: u64) -> Result<Sid, NtStatus> {
    const WITH_IDENTIFIER: u64 = 23;
    const IDENTIFIER_AT: usize = 0x20;
    let found = calls.space(8)?;
    let arguments = [0, name, WITH_IDENTIFIER, found];
    let error = calls.call(accounts, "NetUserGetInfo", &arguments)?;
    if error != 0 {
        tracing::error!(error, "failed to look up account");
        return Err(NtStatus::NOT_FOUND);
    }
    let found = User::<u8>::new(User::new(found).read()?);
    let at = found.byte_offset(IDENTIFIER_AT).cast::<u64>().read()?;
    let identifier = User::<u8>::new(at);
    let len = Sid::len_of(identifier.cast().read()?);
    Sid::from_bytes(&identifier.read_all(len)?)
}

fn administrators(calls: &UserCalls) -> Result<String, NtStatus> {
    const LEN: usize = 256;
    let library = calls.load("sechost.dll")?;
    let group = calls.bytes(&Sid::administrators().to_bytes())?;
    let lens = [
        calls.words(&[LEN as u64])?,
        calls.words(&[LEN as u64])?,
        calls.space(8)?,
    ];
    let (name, domain) = (calls.space(LEN * 2)?, calls.space(LEN * 2)?);
    let arguments = [0, group, name, lens[0], domain, lens[1], lens[2]];
    let is_found = calls.call(library, "LookupAccountSidLocalW", &arguments[1..])?;
    if is_found as u32 == 0 {
        return Err(NtStatus::NOT_FOUND);
    }
    let units = User::<u16>::new(name).read_all(LEN)?;
    let len = units.iter().position(|unit| *unit == 0).unwrap_or(LEN);
    Ok(String::from_utf16_lossy(&units[..len]))
}

fn token_of_logon(calls: &UserCalls) -> Result<Arc<Object>, NtStatus> {
    const PACKAGE: &str = "MICROSOFT_AUTHENTICATION_PACKAGE_V1_0";
    const AT_THE_MACHINE: u64 = 2;
    const THIS_MACHINE: &str = ".";
    const SOURCE: [u8; 8] = *b"User32 \0";
    let authority = calls.load("sspicli.dll")?;
    let own_name = calls.ansi_string("Winlogon")?;
    let (connection, mode) = (calls.space(8)?, calls.space(8)?);
    let arguments = [own_name, connection, mode];
    calls.try_call(authority, "LsaRegisterLogonProcess", &arguments)?;
    let connection = User::<u64>::new(connection).read()?;
    let (package_name, package) = (calls.ansi_string(PACKAGE)?, calls.space(8)?);
    let arguments = [connection, package_name, package];
    calls.try_call(authority, "LsaLookupAuthenticationPackage", &arguments)?;
    let package = User::<u32>::new(package).read()?;

    let domain = to_utf16_bytes(THIS_MACHINE);
    let name = to_utf16_bytes(&Session::current().profile.name);
    let request_len = REQUEST_HEADER_LEN + domain.len() + name.len();
    let request = calls.space(request_len)?;
    User::new(request).write_all(&logon_request(&domain, &name, request))?;
    let source = calls.words(&[u64::from_le_bytes(SOURCE), unique_id()])?;
    let [profile, profile_len, logon, token, sub_status] = {
        let place = || calls.space(8);
        [place()?, place()?, place()?, place()?, place()?]
    };
    let quotas = calls.space(0x30)?;
    let arguments = [
        connection,
        own_name,
        AT_THE_MACHINE,
        package.into(),
        request,
        request_len as u64,
        0,
        source,
        profile,
        profile_len,
        logon,
        token,
        quotas,
        sub_status,
    ];
    calls.try_call(authority, "LsaLogonUser", &arguments)?;
    let token = User::<Handle>::new(token).read()?;
    let token = Process::current().handles.get(token)?;
    token.expect::<Token>()?.set_session(PERSON_SESSION);
    Ok(token)
}

const REQUEST_HEADER_LEN: usize = 0x38;

fn logon_request(domain: &[u8], name: &[u8], at: u64) -> Vec<u8> {
    const INTERACTIVE: u64 = 2;
    let texts = at + REQUEST_HEADER_LEN as u64;
    let len = |text: &[u8]| text.len() as u64 | (text.len() as u64) << 16;
    let after = |texts_before: usize| texts + texts_before as u64;
    let words = [
        INTERACTIVE,
        len(domain),
        after(0),
        len(name),
        after(domain.len()),
        0,
        after(domain.len() + name.len()),
    ];
    let header = words.iter().flat_map(|word| word.to_le_bytes());
    header.chain(domain.iter().chain(name).copied()).collect()
}
