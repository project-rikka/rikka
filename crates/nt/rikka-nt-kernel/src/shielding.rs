use std::path::Path;

use rikka_nt_abi::NtStatus;
use rikka_nt_abi::layout::peb;
use rikka_nt_protection::{Protection, Strength, Withheld};

use crate::access::right;
use crate::objects::Object;
use crate::process::Process;
use crate::session::Session;
use crate::signatures::expect_level;

fn withheld_by(process: &Process) -> Withheld {
    let asker = Process::current();
    match process.protection {
        Some(protection) if process.id() != asker.id() => {
            protection.withheld_from(asker.protection)
        }
        _ => Withheld::default(),
    }
}

pub(crate) fn allowed(object: &Object, access: u32) -> Result<u32, NtStatus> {
    let withheld = match object {
        Object::Process(process) => withheld_by(process).process,
        Object::Thread(thread) => {
            let process = Session::current().process(thread.client.process as u32);
            process.map_or(0, |process| withheld_by(&process).thread)
        }
        _ => 0,
    };
    if withheld == 0 {
        return Ok(access);
    }
    let mapping = object.mapping();
    if mapping.specific(access & !right::MAXIMUM_ALLOWED) & withheld != 0 {
        return Err(NtStatus::ACCESS_DENIED);
    }
    Ok(mapping.granted(access) & !withheld)
}

pub(crate) fn expect_program(program: &Path, protection: Protection) -> Result<(), NtStatus> {
    expect_level(program, protection.level_of_program())
}

pub(crate) fn expect_library(library: &Path) -> Result<(), NtStatus> {
    match Process::current().protection {
        Some(protection) => expect_level(library, protection.level_of_libraries()),
        None => Ok(()),
    }
}

pub(crate) fn block_flags(protection: Option<Protection>) -> u8 {
    match protection.map(|protection| protection.strength) {
        Some(Strength::Full) => peb::PROTECTED,
        Some(Strength::Light) => peb::PROTECTED | peb::PROTECTED_LIGHT,
        None => 0,
    }
}
