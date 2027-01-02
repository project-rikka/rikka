use std::sync::atomic::Ordering;
use std::time::Duration;

use rikka_nt_abi::csr::{
    ConnectionInformation, MessageHeader, PortView, RemotePortView, base_data,
};
use rikka_nt_abi::layout::peb;
use rikka_nt_abi::{Handle, NtStatus};

use rikka_nt_image::Machine;
use rikka_nt_protection::Strength;

use crate::assemblies::{self, Origin};
use crate::cpu::{User, copy_in};
use crate::drives::Redefinition;
use crate::memory::{Placement, Protect};
use crate::objects::{Object, Section, SectionContents, read_text};
use crate::process::Process;
use crate::services::{start_thread, wait_for_end};
use crate::session::Session;
use crate::shared_data::{interrupt_time, system_time};
use crate::subsystem::{host_path, plan_restart};
use crate::thread::process_identifier;

pub(crate) fn directory(session: u32) -> String {
    match session {
        0 => "\\Windows".to_owned(),
        session => format!("\\Sessions\\{session}\\Windows"),
    }
}

const SHARED_LEN: usize = 0x1_0000;
const SERVER_BASE: u64 = 0x1000_0000;
const BASE_SERVER: usize = 1;
const WINDOW_SERVER: u32 = 3;
const BASE_CALLS: u32 = 1;
const EXIT_WINDOWS: u32 = 0x400;
const END_TASK: u32 = 0x401;
const RECORD_SHUTDOWN_REASON: u32 = 0x405;
const CREATE_PROCESS: u32 = 29;
const CREATE_ACTIVATION_CONTEXT: u32 = 30;
const SET_SHUTDOWN_ORDER: u32 = 12;
const GET_SHUTDOWN_ORDER: u32 = 13;
const NOTIFY_BATCH_FILE: u32 = 16;
const NOTIFY_SOUND: u32 = 18;
const RENEW_FILE_MAPPINGS: u32 = 19;
const DEFINE_DEVICE: u32 = 20;
const SET_CLIENT_TIME_ZONE: u32 = 22;
const UPDATE_LANGUAGE_CACHE: u32 = 28;
const ARGUMENTS_AT: usize = size_of::<MessageHeader>() + 8;
const NUMBER_MASK: u32 = 0x0fff_ffff;
const BASE_DATA_AT: usize = 0x100;
const TEXT_AT: usize = BASE_DATA_AT + base_data::LEN;
const NO_CLIENT_TIME_ZONE: u32 = u32::MAX;

struct Image {
    bytes: Vec<u8>,
    text_at: usize,
}

impl Image {
    fn put(&mut self, at: usize, value: &[u8]) {
        self.bytes[at..at + value.len()].copy_from_slice(value);
    }

    fn put_text(&mut self, field: usize, text: &str) {
        let units: Vec<u8> = text
            .encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect();
        let at = BASE_DATA_AT + field;
        let len = units.len() as u16;
        self.put(at, &(len - 2).to_le_bytes());
        self.put(at + 2, &len.to_le_bytes());
        self.put(at + 8, &(SERVER_BASE + self.text_at as u64).to_le_bytes());
        self.put(self.text_at, &units);
        self.text_at += units.len().next_multiple_of(8);
    }
}

pub(crate) fn shared_section(session: u32, build: u16) -> Result<Section, NtStatus> {
    let inside = match session {
        0 => String::new(),
        session => format!("\\Sessions\\{session}"),
    };
    let named_objects = format!("{inside}\\BaseNamedObjects");
    let mut image = Image {
        bytes: vec![0; TEXT_AT + 0x400],
        text_at: TEXT_AT,
    };
    let base_data = SERVER_BASE + BASE_DATA_AT as u64;
    image.put(BASE_SERVER * 8, &base_data.to_le_bytes());
    image.put_text(base_data::WINDOWS_DIRECTORY, "C:\\Windows");
    image.put_text(base_data::SYSTEM_DIRECTORY, "C:\\Windows\\System32");
    image.put_text(base_data::NAMED_OBJECTS, &named_objects);
    image.put_text(
        base_data::APP_CONTAINER_OBJECTS,
        &format!("{inside}\\AppContainerNamedObjects"),
    );
    image.put_text(base_data::USER_OBJECTS, &named_objects);
    let field = |offset: usize| BASE_DATA_AT + offset;
    let now = system_time();
    let boot = now - interrupt_time() as i64;
    image.put(field(base_data::MAJOR_VERSION), &10u16.to_le_bytes());
    image.put(field(base_data::BUILD), &build.to_le_bytes());
    image.put(field(base_data::BOOT_TIME), &boot.to_le_bytes());
    image.put(field(base_data::CURRENT_TIME), &now.to_le_bytes());
    image.put(
        field(base_data::TIME_ZONE),
        &NO_CLIENT_TIME_ZONE.to_le_bytes(),
    );
    image.put(field(base_data::SELF), &base_data.to_le_bytes());

    let no_mapping = SERVER_BASE + image.text_at as u64;
    image.put(field(base_data::FILE_MAPPING), &no_mapping.to_le_bytes());
    image.text_at += base_data::FILE_MAPPING_LEN;

    image.bytes.resize(SHARED_LEN, 0);
    Section::holding(&image.bytes)
}

pub(crate) fn connect(
    client_view: User<PortView>,
    server_view: User<RemotePortView>,
    message_limit: User<u32>,
    information: User<ConnectionInformation>,
) -> Result<(), NtStatus> {
    let process = Process::current();
    if let Some(client_view) = client_view.given() {
        let mut view = client_view.read()?;
        let object = process.handles.get(Handle(view.section))?;
        let range = object.expect::<Section>()?.map(
            &process.memory,
            Placement::ANYWHERE,
            view.section_offset.into(),
            view.view_size as usize,
            Protect::READ_WRITE,
        )?;
        view.view_size = range.len() as u64;
        view.view_base = range.start as u64;
        view.remote_base = range.start as u64;
        client_view.write(view)?;
    }
    if let Some(server_view) = server_view.given() {
        server_view.write(RemotePortView {
            length: size_of::<RemotePortView>() as u32,
            padding: 0,
            view_size: 0,
            view_base: 0,
        })?;
    }
    if let Some(limit) = message_limit.given() {
        limit.write(0x3b8)?;
    }
    let mut connection = information.read()?;
    if connection.server_index == BASE_CALLS {
        remember_control_routine(connection.data);
    }
    connection.shared_base = SERVER_BASE;
    connection.static_data = SERVER_BASE;
    connection.server_process = process_identifier();
    connection.status = NtStatus::SUCCESS.0;
    information.write(connection)
}

fn connect_server(message: User<MessageHeader>) -> Result<NtStatus, NtStatus> {
    let arguments = message.byte_offset(ARGUMENTS_AT);
    let [index, _] = arguments.cast::<[u32; 2]>().read()?;
    let [data, len] = arguments.byte_offset(8).cast::<[u64; 2]>().read()?;
    let subsystem = Session::current().subsystem.as_deref();
    match subsystem {
        Some(subsystem) if index == WINDOW_SERVER => {
            subsystem.connect(User::new(data), len as u32)?;
            hand_over_shared_info(data, len)?;
            Ok(NtStatus::SUCCESS)
        }
        _ => {
            if index == BASE_CALLS && len as u32 == 8 {
                remember_control_routine(User::<u64>::new(data).read()?);
            }
            Ok(NtStatus::SUCCESS)
        }
    }
}

fn hand_over_shared_info(data: u64, len: u64) -> Result<(), NtStatus> {
    const INFO_AT: u64 = 8;
    const IS_WISH: u64 = 1;
    let process = Process::current();
    let is_shielded = process
        .protection
        .is_some_and(|protection| protection.strength == Strength::Full);
    if !is_shielded {
        return Ok(());
    }
    let place = User::<u64>::new(process.peb + peb::KERNEL_CALLBACKS as u64);
    let wish = place.read()?;
    if wish & IS_WISH == 0 {
        return Ok(());
    }
    let [room, to] = User::<[u64; 2]>::new(wish & !IS_WISH).read()?;
    let info_len = len.saturating_sub(INFO_AT).min(u64::from(room as u32));
    let info = User::<u8>::new(data + INFO_AT).read_all(info_len as usize)?;
    User::new(to).write_all(&info)?;
    place.write(0)
}

fn remember_control_routine(routine: u64) {
    let process = Process::current();
    process.control_routine.store(routine, Ordering::Release);
}

fn exit_windows(message: User<MessageHeader>) -> Result<(), NtStatus> {
    let arguments = message.byte_offset(ARGUMENTS_AT).cast::<[u32; 3]>();
    let [_, flags, _] = arguments.read()?;
    tracing::debug!(flags, "restart planned");
    plan_restart(true);
    arguments.write([0, flags, 1])
}

fn tell_of_console_event(message: User<MessageHeader>) -> Result<(), NtStatus> {
    const PROCESS_AT: usize = 0x10;
    const EVENT_AT: usize = 0x18;
    const CLOSE: u32 = 2;
    const CONTROL_C_EXIT: NtStatus = NtStatus(0xc000_013a);
    const PATIENCE: Duration = Duration::from_secs(5);
    let arguments = message.byte_offset(ARGUMENTS_AT).cast::<u8>();
    let process = arguments.byte_offset(PROCESS_AT).cast::<u64>().read()?;
    let event = arguments.byte_offset(EVENT_AT).cast::<u32>().read()?;
    let target = Session::current()
        .process(process as u32)
        .ok_or(NtStatus::INVALID_CID)?;
    let host = u64::from(Process::current().id());
    if target.console_host.load(Ordering::Acquire) & !1 != host {
        return Err(NtStatus::ACCESS_DENIED);
    }
    let routine = target.control_routine.load(Ordering::Acquire);
    let thread = if routine == 0 {
        Err(NtStatus::UNSUCCESSFUL)
    } else {
        start_thread(&target, routine, event.into())
    };
    if event < CLOSE {
        return thread.map(drop);
    }
    if let Ok(thread) = thread {
        wait_for_end(&Object::Thread(thread), PATIENCE)?;
    }
    target.terminate(CONTROL_C_EXIT);
    Ok(())
}

fn read_manifest(stream: User<u8>) -> Result<Vec<u8>, NtStatus> {
    const FROM_PROCESS: u8 = 1;
    const TEXT_LIMIT: u64 = 0x100_0000;
    let [_, _, source] = stream.cast::<[u8; 3]>().read()?;
    let [_, section, at, len] = stream.byte_offset(0x18).cast::<[u64; 4]>().read()?;
    if len > TEXT_LIMIT {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    if source == FROM_PROCESS {
        let mut text = vec![0; len as usize];
        copy_in(at, &mut text)?;
        return Ok(text);
    }
    let process = Process::current();
    let object = process.handles.get(Handle(section))?;
    let section = object.expect::<Section>()?;
    let SectionContents::Data { file, len: whole } = section.contents() else {
        return Err(NtStatus::INVALID_PARAMETER);
    };
    let len = if len == 0 {
        whole.load(Ordering::Acquire).saturating_sub(at)
    } else {
        len
    };
    let mut text = vec![0; len.min(TEXT_LIMIT) as usize];
    let read = rustix::io::pread(file, &mut text, at).map_err(|_| NtStatus::UNSUCCESSFUL)?;
    text.truncate(read);
    Ok(text)
}

fn create_context(message: User<MessageHeader>) -> Result<(), NtStatus> {
    const ARCHITECTURE_AT: usize = 4;
    const X86: u16 = 0;
    const X64: u16 = 9;
    const X86_ON_X64: u16 = 10;
    const MANIFEST_AT: usize = 0x18;
    const MANIFEST_PATH_AT: usize = 0x20;
    const DIRECTORY_AT: usize = 0x88;
    const ANSWER_AT: usize = 0xb8;
    let arguments = message.byte_offset(ARGUMENTS_AT).cast::<u8>();
    let text = read_manifest(arguments.byte_offset(MANIFEST_AT))?;
    let path = read_text(arguments.byte_offset(MANIFEST_PATH_AT).cast())?;
    let mut shown = read_text(arguments.byte_offset(DIRECTORY_AT).cast())?;
    if shown.is_empty() {
        let end = path.rfind('\\').map_or(0, |at| at + 1);
        shown = path[..end].to_owned();
    }
    let process = Process::current();
    let directory = host_path(&shown);
    let architecture = arguments.byte_offset(ARCHITECTURE_AT).cast::<u16>();
    let machine = match architecture.read()? {
        X86 | X86_ON_X64 => Machine::X86,
        X64 => Machine::X64,
        _ if process.narrow.is_some() => Machine::X86,
        _ => Machine::X64,
    };
    tracing::debug!(?machine, path, "makes activation context");
    let origin = Origin {
        manifest_path: &path,
        directory: &directory,
        shown_directory: &shown,
    };
    let context = assemblies::read_manifest(&text)
        .and_then(|manifest| {
            assemblies::context_for(&manifest, origin, machine, &Session::current().volume)
        })
        .map_err(|error| {
            tracing::debug!(%error, path, "failed to make activation context");
            assemblies::status_of(&error)
        })?;
    let address = assemblies::publish(&process.memory, &context)?;
    let answer = arguments.byte_offset(ANSWER_AT).cast::<u64>().read()?;
    User::new(answer).write(address)
}

fn describe_process(message: User<MessageHeader>) -> Result<(), NtStatus> {
    const FLAGS: u64 = 3;
    const SYSTEM_AT: usize = 0xdc;
    const HIGHEST_AT: usize = 0xf0;
    let arguments = message.byte_offset(ARGUMENTS_AT).cast::<u8>();
    let handle = arguments.cast::<u64>().read()? & !FLAGS;
    let object = Process::current().handles.get(Handle(handle))?;
    let Object::Process(process) = &*object else {
        return Err(NtStatus::OBJECT_TYPE_MISMATCH);
    };
    let tested = process.tested;
    let (major, minor) = tested.system.unwrap_or_default();
    arguments
        .byte_offset(SYSTEM_AT)
        .cast::<[u16; 2]>()
        .write([major, minor])?;
    arguments
        .byte_offset(HIGHEST_AT)
        .cast::<u64>()
        .write(tested.highest)
}

fn define_device(message: User<MessageHeader>) -> Result<(), NtStatus> {
    const NAME_AT: usize = 8;
    const TARGET_AT: usize = 0x18;
    const REMOVES: u32 = 2;
    const IS_EXACT: u32 = 4;
    let arguments = message.byte_offset(ARGUMENTS_AT).cast::<u8>();
    let flags = arguments.cast::<u32>().read()?;
    let name = read_text(arguments.byte_offset(NAME_AT).cast())?;
    let target = read_text(arguments.byte_offset(TARGET_AT).cast())?;
    let session = Session::current();
    session.drives.define(
        &session.namespace,
        &name,
        Some(target).filter(|target| !target.is_empty()),
        Redefinition {
            removes: flags & REMOVES != 0,
            is_exact: flags & IS_EXACT != 0,
        },
    )
}

pub(crate) fn call(message: User<MessageHeader>) -> Result<(), NtStatus> {
    let mut header = message.read()?;
    let number = header.number & NUMBER_MASK;
    let (server, function) = (number >> 16, number & 0xffff);
    header.result = match (server, function) {
        (0, 0) => connect_server(message)?.0,
        (WINDOW_SERVER, EXIT_WINDOWS) => match exit_windows(message) {
            Ok(()) => NtStatus::SUCCESS.0,
            Err(status) => status.0,
        },
        (WINDOW_SERVER, RECORD_SHUTDOWN_REASON) => NtStatus::SUCCESS.0,
        (WINDOW_SERVER, END_TASK) => match tell_of_console_event(message) {
            Ok(()) => NtStatus::SUCCESS.0,
            Err(status) => status.0,
        },
        (BASE_CALLS, DEFINE_DEVICE) => match define_device(message) {
            Ok(()) => NtStatus::SUCCESS.0,
            Err(status) => status.0,
        },
        (BASE_CALLS, CREATE_PROCESS) => match describe_process(message) {
            Ok(()) => NtStatus::SUCCESS.0,
            Err(status) => status.0,
        },
        (
            BASE_CALLS,
            NOTIFY_BATCH_FILE
            | NOTIFY_SOUND
            | RENEW_FILE_MAPPINGS
            | SET_CLIENT_TIME_ZONE
            | UPDATE_LANGUAGE_CACHE,
        ) => NtStatus::SUCCESS.0,
        (BASE_CALLS, SET_SHUTDOWN_ORDER) => {
            let [level, flags] = message
                .byte_offset(ARGUMENTS_AT)
                .cast::<[u32; 2]>()
                .read()?;
            tracing::debug!(level, flags, "order of shutdown");
            NtStatus::SUCCESS.0
        }
        (BASE_CALLS, GET_SHUTDOWN_ORDER) => {
            const USUAL_LEVEL: u32 = 0x280;
            let arguments = message.byte_offset(ARGUMENTS_AT);
            arguments.cast::<[u32; 2]>().write([USUAL_LEVEL, 0])?;
            NtStatus::SUCCESS.0
        }
        (BASE_CALLS, CREATE_ACTIVATION_CONTEXT) => match create_context(message) {
            Ok(()) => NtStatus::SUCCESS.0,
            Err(status) => status.0,
        },
        _ => {
            tracing::warn!(server, function, "unknown subsystem call");
            NtStatus::NOT_IMPLEMENTED.0
        }
    };
    message.write(header)
}
