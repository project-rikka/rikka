mod cards;
mod configuration;
mod echo;
mod links;
mod resolver;
mod resolving;
mod settings;
mod sockets;
mod tables;
mod telling;

use std::sync::{Arc, OnceLock, Weak};

use rikka_nt_abi::{Guid, NtStatus};
use rikka_nt_shared::Mutex;

use super::{Control, Device};
use crate::cpu::User;
use crate::io::{Progress, Request};
use crate::narrow::Width;
use crate::process::Process;
use crate::session::Session;
pub(crate) use cards::NetworkCard;
pub(crate) use links::send_through;
pub(crate) use resolver::Resolver;
use tables::{Group, INTERNET_INTERFACES, Module, Row};
pub(crate) use telling::NetworkState;

mod code {
    pub(super) const GET_PARAMETER: u32 = 0x12_0007;
    pub(super) const SET_PARAMETER: u32 = 0x12_000b;
    pub(super) const GET_ALL_PARAMETERS: u32 = 0x12_000f;
    pub(super) const SET_ALL_PARAMETERS: u32 = 0x12_0013;
    pub(super) const ENUMERATE: u32 = 0x12_001b;
    pub(super) const REGISTER_FOR_CHANGES: u32 = 0x12_001f;
    pub(super) const DEREGISTER: u32 = 0x12_0023;
    pub(super) const REQUEST_CHANGES: u32 = 0x12_003f;
    pub(super) const CANCEL_CHANGES: u32 = 0x12_0040;
}

const COMPARTMENTS: u64 = 2;

const BEST_ROUTE: u64 = 0;
const RESOLVED_NEIGHBOUR: u64 = 0x14;

const GROUPS: i32 = libc::RTMGRP_LINK
    | libc::RTMGRP_IPV4_IFADDR
    | libc::RTMGRP_IPV6_IFADDR
    | libc::RTMGRP_IPV4_ROUTE
    | libc::RTMGRP_IPV6_ROUTE;

#[derive(Debug)]
pub(crate) struct Network;

pub(crate) fn physical_address<const LEN: usize>() -> Option<[u8; LEN]> {
    let links = links::links().ok()?;
    links
        .iter()
        .filter(|link| link.is_physical)
        .find_map(|link| {
            let made_with = <[u8; LEN]>::try_from(link.permanent_address.as_slice());
            made_with
                .or_else(|_| link.address.as_slice().try_into())
                .ok()
        })
}

#[derive(Clone, Copy, Debug)]
struct Column {
    to: User<u8>,
    len: usize,
}

impl Column {
    fn write(&self, index: usize, bytes: &[u8]) -> Result<(), NtStatus> {
        if self.to.is_null() || self.len == 0 {
            return Ok(());
        }
        let mut row = bytes.to_vec();
        row.resize(self.len, 0);
        self.to.byte_offset(index * self.len).write_all(&row)
    }
}

struct Call(Vec<u64>);

fn joined_fields(code: u32) -> &'static [usize] {
    match code {
        code::GET_PARAMETER => &[5, 11],
        code::GET_ALL_PARAMETERS | code::ENUMERATE => &[5],
        _ => &[],
    }
}

impl Call {
    fn read(control: &Control) -> Result<Self, NtStatus> {
        const MODULE_AT: usize = 2;
        let words = match Width::of_process() {
            Width::Wide => {
                let words = control.input.as_chunks().0.iter();
                words.map(|bytes| u64::from_le_bytes(*bytes)).collect()
            }
            Width::Narrow => {
                let halves = control.input.as_chunks().0.iter();
                let halves = halves.map(|bytes| u64::from(u32::from_le_bytes(*bytes)));
                let joined = joined_fields(control.code);
                let mut words: Vec<u64> = Vec::new();
                for (index, half) in halves.enumerate() {
                    match words.last_mut() {
                        Some(word) if joined.contains(&index) => *word |= half << 32,
                        _ => words.push(half),
                    }
                }
                words
            }
        };
        if words.len() <= MODULE_AT {
            return Err(NtStatus::INVALID_PARAMETER);
        }
        Ok(Self(words))
    }

    fn word(&self, index: usize) -> u64 {
        self.0.get(index).copied().unwrap_or_default()
    }

    fn half(&self, index: usize) -> usize {
        self.word(index) as u32 as usize
    }

    fn module(&self, index: usize) -> Result<Module, NtStatus> {
        const GUID_AT: usize = 8;
        let guid = User::<u8>::new(self.word(index))
            .byte_offset(GUID_AT)
            .read_all(size_of::<[u8; 16]>())?;
        let guid = guid.try_into().map_err(|_| NtStatus::INVALID_PARAMETER)?;
        Module::from_guid(guid).ok_or_else(|| {
            tracing::debug!(?guid, "unknown network module");
            NtStatus::NOT_FOUND
        })
    }

    fn column(&self, index: usize) -> Column {
        Column {
            to: User::new(self.word(index)),
            len: self.half(index + 1),
        }
    }

    fn row(&self) -> Result<Row, NtStatus> {
        const TABLE: usize = 3;
        const KEY: usize = 5;
        let module = self.module(2)?;
        let table = self.half(TABLE) as u64;
        let column = self.column(KEY);
        let mut key = if column.to.is_null() {
            Vec::new()
        } else {
            column.to.read_all(column.len)?
        };
        let is_internet = matches!(module, Module::Internet4 | Module::Internet6);
        if is_internet && table == COMPARTMENTS && key.iter().all(|byte| *byte == 0) {
            key = tables::COMPARTMENT.to_le_bytes().to_vec();
        }
        if is_internet && table == BEST_ROUTE {
            return tables::best_route(module, &key);
        }
        if is_internet && table == RESOLVED_NEIGHBOUR {
            return resolving::resolve(module, &key);
        }
        tables::rows(module, table)?
            .into_iter()
            .find(|row| {
                let len = row.key.len().min(key.len());
                row.key[..len] == key[..len]
            })
            .ok_or_else(|| {
                tracing::debug!(?module, table, ?key, "no such network row");
                NtStatus::NOT_FOUND
            })
    }
}

fn enumerate(control: &Control) -> Result<Progress, NtStatus> {
    const COUNT: usize = 13;
    const COUNT_AT: usize = 0x68;
    const NARROW_COUNT_AT: usize = 0x38;
    let call = Call::read(control)?;
    let columns = [5, 7, 9, 11].map(|index| call.column(index));
    let room = call.half(COUNT);
    let rows = tables::rows(call.module(2)?, call.word(3))?;
    let is_counting = columns.iter().all(|column| column.to.is_null());
    let written = if is_counting { 0 } else { rows.len().min(room) };
    for (index, row) in rows.iter().take(written).enumerate() {
        let groups = [&row.key, &row.settable, &row.changing, &row.fixed];
        for (column, bytes) in columns.iter().zip(groups) {
            column.write(index, bytes)?;
        }
    }
    let mut answer = control.input.clone();
    let count = if is_counting { rows.len() } else { written };
    let count_at = match Width::of_process() {
        Width::Narrow => NARROW_COUNT_AT,
        Width::Wide => COUNT_AT,
    };
    if let Some(field) = answer
        .get_mut(count_at..)
        .and_then(|rest| rest.first_chunk_mut())
    {
        *field = (count as u32).to_le_bytes();
    }
    Ok(Progress::Done {
        status: if is_counting || written == rows.len() {
            NtStatus::SUCCESS
        } else {
            NtStatus::BUFFER_OVERFLOW
        },
        bytes: answer,
    })
}

fn get_all(call: &Call) -> Result<Progress, NtStatus> {
    let row = call.row()?;
    for (index, bytes) in [(7, &row.settable), (9, &row.changing), (11, &row.fixed)] {
        call.column(index).write(0, bytes)?;
    }
    Ok(Progress::done(Vec::new()))
}

fn get_one(call: &Call) -> Result<Progress, NtStatus> {
    const GROUP: usize = 7;
    const TO: usize = 8;
    const LEN: usize = 9;
    let group = match call.half(GROUP) {
        0 => Group::Settable,
        1 => Group::Changing,
        2 => Group::Fixed,
        _ => return Err(NtStatus::INVALID_PARAMETER),
    };
    let row = call.row()?;
    let offset = (call.word(LEN) >> 32) as usize;
    let known = row.group(group).get(offset..).unwrap_or_default();
    let column = Column {
        to: User::new(call.word(TO)),
        len: call.half(LEN),
    };
    column.write(0, &known[..known.len().min(column.len)])?;
    Ok(Progress::done(Vec::new()))
}

fn set_all(call: &Call) -> Result<Progress, NtStatus> {
    const KEY: usize = 5;
    const SETTABLE: usize = 7;
    if let Some(version) = echo::version_of(call) {
        echo::send(call, version)?;
        return Ok(Progress::done(Vec::new()));
    }
    let (module, table) = (call.module(2)?, call.half(3) as u64);
    let is_internet = matches!(module, Module::Internet4 | Module::Internet6);
    let is_of_system = Process::current().session() == 0;
    if !is_internet || table != INTERNET_INTERFACES || !is_of_system {
        return Err(NtStatus::ACCESS_DENIED);
    }
    let (key, settable) = (call.column(KEY), call.column(SETTABLE));
    let key = key.to.read_all(key.len)?;
    let settable = settable.to.read_all(settable.len)?;
    let network = &Session::current().network;
    network.settings.set(module, table, key, &settable);
    network.note_change();
    Ok(Progress::done(Vec::new()))
}

pub(super) trait Listener: Send + Sync {
    fn hear_change(self: Arc<Self>);
}

#[derive(Default)]
struct Watcher {
    waiting: Mutex<Vec<Arc<Request>>>,
    listeners: Mutex<Vec<Weak<dyn Listener>>>,
}

fn watcher() -> Result<&'static Watcher, NtStatus> {
    static WATCHER: OnceLock<Option<Watcher>> = OnceLock::new();
    const NAME: &str = "rikka-nt-network";
    let started = WATCHER.get_or_init(|| {
        let file = links::open(GROUPS as u32)
            .inspect_err(|error| tracing::warn!("failed to watch network: {error}"))
            .ok()?;
        rikka_nt_shared::spawn(
            std::thread::Builder::new().name(NAME.to_owned()),
            move || {
                let mut message = vec![0; 32 << 10];
                while links::receive(&file, &mut message).is_ok() {
                    configuration::publish();
                    if let Ok(watcher) = watcher() {
                        let waiting = std::mem::take(&mut *watcher.waiting.lock());
                        for request in waiting {
                            request.finish(Ok(Progress::done(Vec::new())));
                        }
                        let listeners = std::mem::take(&mut *watcher.listeners.lock());
                        for listener in listeners.iter().filter_map(Weak::upgrade) {
                            listener.hear_change();
                        }
                    }
                }
            },
        )
        .ok()?;
        Some(Watcher::default())
    });
    started.as_ref().ok_or(NtStatus::INSUFFICIENT_RESOURCES)
}

pub(super) fn await_change(request: &Arc<Request>) -> Result<Progress, NtStatus> {
    request.defer();
    let mut waiting = watcher()?.waiting.lock();
    waiting.retain(|request| request.is_pending());
    waiting.push(request.clone());
    Ok(Progress::Pending)
}

pub(super) fn tell_change(listener: Weak<dyn Listener>) -> Result<(), NtStatus> {
    let mut listeners = watcher()?.listeners.lock();
    listeners.retain(|known| known.strong_count() > 0 && !known.ptr_eq(&listener));
    listeners.push(listener);
    Ok(())
}

#[derive(Debug)]
pub(crate) struct Adapter {
    pub(crate) name: String,
    pub(crate) description: String,
    pub(crate) identifier: Guid,
    pub(crate) index: u32,
    pub(crate) kind: u16,
    pub(crate) card: Option<NetworkCard>,
}

pub(crate) fn adapters() -> Vec<Adapter> {
    let links = links::links()
        .inspect_err(|error| tracing::warn!("failed to list network interfaces: {error}"))
        .unwrap_or_default();
    let leads_out = |link: &&links::Link| !tables::is_loopback(link);
    let adapter = |link: &links::Link| Adapter {
        name: link.name.clone(),
        description: link.description.clone(),
        identifier: tables::guid(link),
        index: link.index,
        kind: tables::kind_of(link),
        card: link.card.clone(),
    };
    links.iter().filter(leads_out).map(adapter).collect()
}

pub(super) struct LocalAddress {
    pub(super) address: Vec<u8>,
    pub(super) scope: u32,
}

pub(super) fn local_addresses(family: i32) -> std::io::Result<Vec<LocalAddress>> {
    const LOOPBACK_V4: u8 = 127;
    let is_loopback = |address: &[u8]| match address {
        [LOOPBACK_V4, _, _, _] => true,
        [zeros @ .., 1] => address.len() == 16 && zeros.iter().all(|byte| *byte == 0),
        _ => false,
    };
    let locals = links::locals(family)?.into_iter();
    Ok(locals
        .filter(|local| !is_loopback(&local.address))
        .map(|local| LocalAddress {
            scope: if local.address.starts_with(&[0xfe, 0x80]) {
                local.index
            } else {
                0
            },
            address: local.address,
        })
        .collect())
}

pub(super) fn open() -> Arc<dyn Device> {
    static IS_PUBLISHED: OnceLock<()> = OnceLock::new();
    IS_PUBLISHED.get_or_init(configuration::publish);
    Arc::new(Network)
}

impl Device for Network {
    fn control(&self, control: Control, request: &Arc<Request>) -> Result<Progress, NtStatus> {
        match control.code {
            code::CANCEL_CHANGES => {
                let mut block = [0; size_of::<u64>()];
                let len = control.input.len().min(block.len());
                block[..len].copy_from_slice(&control.input[..len]);
                let block = u64::from_le_bytes(block);
                let mut waiting = watcher()?.waiting.lock();
                let canceled = waiting
                    .extract_if(.., |request| request.block() == block)
                    .collect::<Vec<_>>();
                drop(waiting);
                for request in canceled {
                    request.finish(Err(NtStatus::CANCELLED));
                }
                Ok(Progress::done(Vec::new()))
            }
            code::REQUEST_CHANGES => {
                Call::read(&control)?.module(1)?;
                await_change(request)
            }
            code::REGISTER_FOR_CHANGES => {
                let call = Call::read(&control)?;
                let (module, table) = (call.module(1)?, call.half(2) as u64);
                Session::current().network.subscribe(module, table)?;
                let registration = call.0.last().copied().unwrap_or_default();
                Width::of_process().write(registration, crate::security::unique_id())?;
                Ok(Progress::done(Vec::new()))
            }
            code::DEREGISTER => Ok(Progress::done(Vec::new())),
            code::GET_PARAMETER => get_one(&Call::read(&control)?),
            code::GET_ALL_PARAMETERS => get_all(&Call::read(&control)?),
            code::ENUMERATE => enumerate(&control),
            code::SET_ALL_PARAMETERS => set_all(&Call::read(&control)?),
            code::SET_PARAMETER => Err(NtStatus::ACCESS_DENIED),
            code => {
                tracing::debug!(code = format_args!("{code:#x}"), "unknown network call");
                Err(NtStatus::INVALID_DEVICE_REQUEST)
            }
        }
    }
}
