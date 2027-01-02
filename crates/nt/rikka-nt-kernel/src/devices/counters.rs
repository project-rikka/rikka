use std::any::Any;
use std::sync::Arc;

use rikka_nt_abi::{Handle, NtStatus};
use rikka_nt_counters::{Instance, Item, Meter, PROCESSORS, Query, Reading, names};
use rikka_sync::Mutex;

use super::{Control, Device};
use crate::bytes::{byte, half, short, word};
use crate::cpu::User;
use crate::files::File;
use crate::io::{Progress, Request};
use crate::objects::{Foreign, Object};
use crate::power::Speed;
use crate::process::Process;
use crate::processor;
use crate::text::from_utf16_bytes;
use crate::topology::Topology;

mod code {
    pub(super) const CREATE_QUERY: u32 = 0x22_4003;
    pub(super) const ADD_ITEM: u32 = 0x22_4007;
    pub(super) const REMOVE_ITEM: u32 = 0x22_400b;
    pub(super) const SET_ITEM_DATA: u32 = 0x22_400f;
    pub(super) const COLLECT: u32 = 0x22_4013;
    pub(super) const LIST_INSTANCES: u32 = 0x22_4017;
    pub(super) const REGISTER: u32 = 0x22_4023;
    pub(super) const DISCONNECT: u32 = 0x22_402f;
}

const KIND: &str = "PcwObject";

#[derive(Debug)]
pub(super) struct Counters;

#[derive(Debug, Default)]
struct Asked {
    query: Query,
    meter: Meter,
}

#[derive(Debug)]
struct Registration;

fn readings() -> Vec<Reading> {
    processor::times()
        .into_iter()
        .zip(Topology::current().hosts())
        .map(|(times, host)| {
            let speed = Speed::of(*host);
            Reading {
                times,
                frequency: speed.current,
                nominal: speed.highest,
            }
        })
        .collect()
}

fn blank_readings() -> Vec<Reading> {
    vec![Reading::default(); Topology::current().processor_count() as usize]
}

fn instances(set: &str, meter: &mut Meter, readings: fn() -> Vec<Reading>) -> Vec<Instance> {
    if !set.eq_ignore_ascii_case(PROCESSORS) {
        tracing::debug!(set, "nothing counts for this set");
        return Vec::new();
    }
    meter.follow(&readings())
}

impl Asked {
    fn answer(&mut self) -> Vec<u8> {
        let Self { query, meter } = self;
        query.collect(|set| instances(set, meter, readings))
    }
}

fn text(address: u64, len: u16) -> Result<String, NtStatus> {
    from_utf16_bytes(&User::<u8>::new(address).read_all(len.into())?)
}

fn behind<T: Any + Send + Sync>(handle: u64) -> Result<Arc<T>, NtStatus> {
    let object = Process::current().handles.get(Handle(handle))?;
    object.expect_foreign()
}

fn asked(handle: u64) -> Result<Arc<Mutex<Asked>>, NtStatus> {
    behind(handle)
}

fn open(data: impl Any + Send + Sync) -> Vec<u8> {
    const ALL_ACCESS: u32 = 0x1f_0003;
    let data = Arc::new(data);
    let object = Object::Foreign(Foreign { kind: KIND, data });
    let handles = &Process::current().handles;
    let handle = handles.insert(Arc::new(object), ALL_ACCESS, false);
    handle.0.to_le_bytes().to_vec()
}

fn register(input: &[u8]) -> Result<Vec<u8>, NtStatus> {
    let set = text(word(input, 8), short(input, 0))?;
    let told = Process::current().handles.get(Handle(word(input, 0x10)))?;
    if !told.expect::<File>()?.completion.has_port() {
        return Err(NtStatus::INVALID_HANDLE);
    }
    tracing::debug!(set, "a program counts for a set");
    Ok(open(Registration))
}

fn disconnect(input: &[u8]) -> Result<Vec<u8>, NtStatus> {
    const IS_BEING_ASKED: bool = false;
    behind::<Registration>(word(input, 0))?;
    Ok(vec![IS_BEING_ASKED.into()])
}

fn add_item(input: &[u8]) -> Result<Vec<u8>, NtStatus> {
    const ANY_NUMBER: u32 = u32::MAX;
    let number = half(input, 8);
    let item = Item {
        takes_all: byte(input, 0) != 0,
        set: text(word(input, 0x18), short(input, 2))?,
        instance: text(word(input, 0x20), short(input, 4))?,
        number: (number != ANY_NUMBER).then_some(number),
        data: word(input, 0x28),
        counters: word(input, 0x30),
    };
    let number = asked(word(input, 0x10))?.lock().query.add(item);
    Ok(number.to_le_bytes().to_vec())
}

fn whole(bytes: Vec<u8>, capacity: usize) -> Progress {
    if bytes.len() > capacity {
        Progress::Partly(bytes.len())
    } else {
        Progress::done(bytes)
    }
}

impl Device for Counters {
    fn control(&self, call: Control, _request: &Arc<Request>) -> Result<Progress, NtStatus> {
        let input = &call.input;
        let bytes = match call.code {
            code::CREATE_QUERY => open(Mutex::new(Asked::default())),
            code::ADD_ITEM => add_item(input)?,
            code::REMOVE_ITEM => {
                let item = half(input, 0);
                let is_gone = asked(word(input, 8))?.lock().query.remove(item);
                is_gone.then(Vec::new).ok_or(NtStatus::NOT_FOUND)?
            }
            code::SET_ITEM_DATA => {
                let asked = asked(word(input, 8))?;
                let mut asked = asked.lock();
                let item = asked.query.item(half(input, 0));
                item.ok_or(NtStatus::NOT_FOUND)?.data = word(input, 0x10);
                Vec::new()
            }
            code::COLLECT => {
                let answer = asked(word(input, 0))?.lock().answer();
                return Ok(whole(answer, call.capacity));
            }
            code::LIST_INSTANCES => {
                let set = text(word(input, 8), short(input, 0))?;
                let pattern = text(word(input, 0x10), short(input, 2))?;
                let known = instances(&set, &mut Meter::default(), blank_readings);
                return Ok(whole(names(&known, &pattern), call.capacity));
            }
            code::REGISTER => register(input)?,
            code::DISCONNECT => disconnect(input)?,
            code => {
                tracing::warn!(
                    code = format_args!("{code:#x}"),
                    "unknown call of performance counters"
                );
                return Err(NtStatus::NOT_SUPPORTED);
            }
        };
        Ok(Progress::done(bytes))
    }
}
