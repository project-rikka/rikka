use rikka_nt_abi::{Handle, NtStatus, Plain};

use crate::compatibility::FOUND_LEN;
use crate::cpu::User;
use crate::objects::Object;
use crate::process::Process;
use crate::services::arguments::{DONE, Reply};
use crate::session::Session;

const LOOK_UP_PACKAGE: u32 = 0;
const MAP_QUIRKS: u32 = 8;
const LOOK_UP_PROGRAM: u32 = 11;
const FOUND: u32 = 1;

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(in crate::services) struct Request {
    wanted: u32,
    flags: u32,
    reserved: [u64; 2],
    file: Handle,
    process: Handle,
    machine: u32,
    padding: u32,
    path: [u64; 2],
    environment: u64,
    environment_len: u32,
    more_padding: u32,
    command_line: [u64; 2],
}

unsafe impl Plain for Request {}

const ANSWER_AT: usize = 0x178;

fn answer(request: User<Request>) -> User<[u64; 2]> {
    request.cast::<u8>().byte_offset(ANSWER_AT).cast()
}

fn answer_len(request: User<Request>) -> User<u32> {
    answer(request)
        .cast::<u8>()
        .byte_offset(size_of::<u64>())
        .cast()
}

pub(in crate::services) fn control(service: u32, request: User<Request>) -> Reply {
    match service {
        LOOK_UP_PACKAGE => {
            answer_len(request).write(0)?;
            DONE
        }
        MAP_QUIRKS => {
            let [to, _] = answer(request).read()?;
            let table = Session::current().compatibility.map_quirks()?;
            User::<u64>::new(to).write(table)?;
            DONE
        }
        LOOK_UP_PROGRAM => look_up_program(request),
        _ => Err(NtStatus::NOT_FOUND),
    }
}

fn look_up_program(request: User<Request>) -> Reply {
    let asked = request.read()?;
    let object = Process::current().handles.get(asked.process)?;
    let Object::Process(process) = &*object else {
        return Err(NtStatus::OBJECT_TYPE_MISMATCH);
    };
    let letters = User::<u16>::new(asked.environment);
    let environment = letters.read_all(asked.environment_len as usize / size_of::<u16>())?;
    let environment = String::from_utf16_lossy(&environment);
    let session = Session::current();
    let fixes = session
        .compatibility
        .fixes_for(process, &environment)
        .ok_or(NtStatus::NOT_FOUND)?;
    let [at, len] = answer(request).read()?;
    let mut record = Vec::with_capacity(2 * size_of::<u32>() + FOUND_LEN);
    record.extend(FOUND.to_le_bytes());
    record.extend((FOUND_LEN as u32).to_le_bytes());
    record.extend(&fixes.found);
    let has_room = record.len() <= len as u32 as usize;
    answer_len(request).write(record.len() as u32)?;
    if !has_room {
        return Err(NtStatus::BUFFER_TOO_SMALL);
    }
    User::new(at).write_all(&record)?;
    DONE
}
