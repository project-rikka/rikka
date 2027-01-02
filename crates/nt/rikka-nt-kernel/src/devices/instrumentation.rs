use std::sync::Arc;

use rikka_nt_abi::{Handle, NtStatus, UnicodeString};

use super::{Control, Device};
use crate::cpu::User;
use crate::io::{Progress, Request};
use crate::narrow::Width;
use crate::objects::{Foreign, Object, read_text};
use crate::process::Process;
use crate::services::{Fields, smbios};

const OBJECT_KIND: &str = "WmiGuid";
const HEADER_LEN: usize = 0x30;

mod code {
    pub(super) const QUERY_ALL: u32 = 0x22_4000;
    pub(super) const QUERY_ONE: u32 = 0x22_4004;
    pub(super) const OPEN: u32 = 0x22_413c;
    pub(super) const OPEN_FOR_SET: u32 = 0x22_4140;
}

mod flag {
    pub(super) const ALL_DATA: u32 = 0x1;
    pub(super) const SINGLE_INSTANCE: u32 = 0x2;
    pub(super) const FIXED_INSTANCE_SIZE: u32 = 0x10;
    pub(super) const TOO_SMALL: u32 = 0x20;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Block {
    Smbios,
}

impl Block {
    fn find(identifier: &str) -> Option<Self> {
        const SMBIOS: &str = "8f680850-a584-11d1-bf38-00a0c9062910";
        identifier
            .eq_ignore_ascii_case(SMBIOS)
            .then_some(Self::Smbios)
    }

    fn instance(self) -> &'static str {
        match self {
            Self::Smbios => "SMBiosData",
        }
    }

    fn data(self) -> Vec<u8> {
        match self {
            Self::Smbios => smbios(),
        }
    }
}

fn open_block(mut input: Vec<u8>) -> Result<Progress, NtStatus> {
    const PREFIX: &str = "\\WmiGuid\\";
    const NAME_SLOT: usize = 2;
    let width = Width::of_process();
    let slot_len = width.slot(0, 1) as usize;
    let (access_at, handle_at) = (slot_len, slot_len * 2);
    if input.len() < handle_at + slot_len {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    let mut attributes = [0; 8];
    attributes[..slot_len].copy_from_slice(&input[..slot_len]);
    let name = width.read(width.slot(u64::from_le_bytes(attributes), NAME_SLOT))?;
    let name = read_text(User::<UnicodeString>::new(name))?;
    let block = name.strip_prefix(PREFIX).and_then(Block::find);
    let Some(block) = block else {
        tracing::debug!(name, "no such block of instrumentation");
        return Err(NtStatus::WMI_GUID_NOT_FOUND);
    };
    let access = input[access_at..].first_chunk().copied();
    let access = access.map_or(0, u32::from_le_bytes);
    let object = Object::Foreign(Foreign {
        kind: OBJECT_KIND,
        data: Arc::new(block),
    });
    let handles = &Process::current().handles;
    let handle = handles.insert(Arc::new(object), access, false);
    input[handle_at..handle_at + slot_len].copy_from_slice(&handle.0.to_le_bytes()[..slot_len]);
    Ok(Progress::done(input))
}

fn block_of(input: &[u8]) -> Result<Block, NtStatus> {
    const HANDLE_AT: usize = 0x10;
    let handle = input
        .get(HANDLE_AT..)
        .and_then(|rest| rest.first_chunk())
        .ok_or(NtStatus::INVALID_PARAMETER)?;
    let handle = Handle(u64::from_le_bytes(*handle));
    let object = Process::current().handles.get(handle)?;
    Ok(*object.expect_foreign()?)
}

fn header(input: &[u8], len: usize, flags: u32) -> Fields {
    const TIME_AT: usize = 0x10;
    const FLAGS_AT: usize = 0x2c;
    Fields::default()
        .half(len as u32)
        .bytes(&input[4..TIME_AT])
        .word(crate::shared_data::system_time() as u64)
        .bytes(&input[TIME_AT + 8..FLAGS_AT])
        .half(flags)
}

fn fitting(input: &[u8], answer: Vec<u8>, capacity: usize) -> Result<Progress, NtStatus> {
    const LEN: usize = HEADER_LEN + 8;
    if answer.len() <= capacity {
        return Ok(Progress::done(answer));
    }
    if capacity < LEN {
        return Err(NtStatus::BUFFER_TOO_SMALL);
    }
    let needed = header(input, LEN, flag::TOO_SMALL)
        .half(answer.len() as u32)
        .until(LEN);
    Ok(Progress::done(needed.into_bytes()))
}

fn query_all(input: &[u8], capacity: usize) -> Result<Progress, NtStatus> {
    const DATA_AT: usize = 0x40;
    let block = block_of(input)?;
    let data = block.data();
    let names_at = (DATA_AT + data.len()).next_multiple_of(4);
    let name = crate::text::to_utf16_bytes(block.instance());
    let len = names_at + 4 + 2 + name.len();
    let answer = header(input, len, flag::ALL_DATA | flag::FIXED_INSTANCE_SIZE)
        .half(DATA_AT as u32)
        .half(1)
        .half(names_at as u32)
        .half(data.len() as u32)
        .bytes(&data)
        .until(names_at)
        .half(names_at as u32 + 4)
        .short(name.len() as u16)
        .bytes(&name);
    fitting(input, answer.into_bytes(), capacity)
}

fn query_one(input: &[u8], capacity: usize) -> Result<Progress, NtStatus> {
    const DATA_OFFSET_AT: usize = 0x38;
    const REST_AT: usize = 0x40;
    if input.len() < REST_AT {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    let data = block_of(input)?.data();
    let data_at = input.len().next_multiple_of(8);
    let answer = header(input, data_at + data.len(), flag::SINGLE_INSTANCE)
        .bytes(&input[HEADER_LEN..DATA_OFFSET_AT])
        .half(data_at as u32)
        .half(data.len() as u32)
        .bytes(&input[REST_AT..])
        .until(data_at)
        .bytes(&data);
    fitting(input, answer.into_bytes(), capacity)
}

#[derive(Debug)]
pub(super) struct Instrumentation;

impl Device for Instrumentation {
    fn control(&self, call: Control, _request: &Arc<Request>) -> Result<Progress, NtStatus> {
        match call.code {
            code::OPEN | code::OPEN_FOR_SET => open_block(call.input),
            code::QUERY_ALL | code::QUERY_ONE if call.input.len() < HEADER_LEN => {
                Err(NtStatus::INVALID_PARAMETER)
            }
            code::QUERY_ALL => query_all(&call.input, call.capacity),
            code::QUERY_ONE => query_one(&call.input, call.capacity),
            code => {
                let code = format_args!("{code:#x}");
                tracing::debug!(
                    code,
                    len = call.input.len(),
                    "unknown call of instrumentation"
                );
                Err(NtStatus::INVALID_DEVICE_REQUEST)
            }
        }
    }
}
