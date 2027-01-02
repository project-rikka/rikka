use std::collections::BTreeMap;
use std::convert::Infallible;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};

use rikka_nt_abi::{Guid, NtStatus};
use rikka_nt_shared::{Condvar, Mutex};

use super::links;
use super::settings::Settings;
use super::tables::{self, Group, Module, Row};
use crate::cpu::{User, call_function};
use crate::process::Process;
use crate::services::Fields;
use crate::session::{Session, run_part};
use crate::user_calls::UserCalls;

type Known = BTreeMap<Vec<u8>, [Vec<u8>; 2]>;

#[derive(Debug)]
struct Subscription {
    module: Module,
    table: u64,
    known: Known,
}

#[derive(Debug, Default)]
pub(crate) struct NetworkState {
    pub(super) settings: Settings,
    subscriptions: Mutex<Vec<Subscription>>,
    changes: Mutex<u64>,
    changed: Condvar,
    has_teller: AtomicBool,
}

enum Event {
    Changed(Group, Vec<u8>),
    Added,
    Left,
}

struct News {
    module: Module,
    table: u64,
    key: Vec<u8>,
    event: Event,
}

fn steady(module: Module, table: u64, row: Row) -> [Vec<u8>; 2] {
    const INTERFACES: u64 = 0;
    const COUNTERS_AT: usize = 0x28;
    let mut changing = row.changing;
    if module == Module::Interfaces && table == INTERFACES {
        changing.truncate(COUNTERS_AT);
    }
    [row.settable, changing]
}

fn now(module: Module, table: u64) -> Option<Known> {
    let rows = tables::rows(module, table).ok()?.into_iter();
    Some(
        rows.map(|row| (row.key.clone(), steady(module, table, row)))
            .collect(),
    )
}

impl Subscription {
    fn news(&mut self) -> Vec<News> {
        let (module, table) = (self.module, self.table);
        let Some(now) = now(module, table) else {
            return Vec::new();
        };
        let before = std::mem::replace(&mut self.known, now);
        let tell = |key: &Vec<u8>, event| News {
            module,
            table,
            key: key.clone(),
            event,
        };
        let mut news: Vec<_> = before
            .keys()
            .filter(|key| !self.known.contains_key(*key))
            .map(|key| tell(key, Event::Left))
            .collect();
        for (key, groups) in &self.known {
            let Some(before) = before.get(key) else {
                news.push(tell(key, Event::Added));
                continue;
            };
            let named = [Group::Settable, Group::Changing];
            for ((group, now), before) in named.into_iter().zip(groups).zip(before) {
                if now != before {
                    news.push(tell(key, Event::Changed(group, now.clone())));
                }
            }
        }
        news
    }
}

impl NetworkState {
    pub(super) fn subscribe(&self, module: Module, table: u64) -> Result<(), NtStatus> {
        tracing::debug!(?module, table, "changes of network wanted");
        let mut subscriptions = self.subscriptions.lock();
        let is_known = subscriptions
            .iter()
            .any(|known| known.module == module && known.table == table);
        if !is_known {
            subscriptions.push(Subscription {
                module,
                table,
                known: now(module, table).unwrap_or_default(),
            });
        }
        drop(subscriptions);
        if self.has_teller.swap(true, Ordering::AcqRel) {
            return Ok(());
        }
        run_part(None, Some(tell)).inspect_err(|_| self.lose_teller())
    }

    fn lose_teller(&self) {
        self.has_teller.store(false, Ordering::Release);
    }

    pub(super) fn note_change(&self) {
        *self.changes.lock() += 1;
        self.changed.notify_all();
    }

    fn wait_for_change(&self, seen: &mut u64) {
        let changes = self
            .changed
            .wait_while(self.changes.lock(), |now| *now == *seen);
        *seen = *changes;
    }

    fn news(&self) -> Vec<News> {
        let mut subscriptions = self.subscriptions.lock();
        subscriptions
            .iter_mut()
            .flat_map(Subscription::news)
            .collect()
    }
}

impl News {
    fn marshal(&self) -> Vec<u8> {
        const GUID_AT: usize = 0x14;
        const MODULE_LEN: u16 = 0x18;
        const NAMED_BY_GUID: u16 = 1;
        const ALL_COMPARTMENTS: u32 = 0;
        const TARGET: u32 = 0x0002_0000;
        let (kind, group, data) = match &self.event {
            Event::Changed(group, data) => (0, *group, data.as_slice()),
            Event::Added => (1, Group::Settable, &[][..]),
            Event::Left => (2, Group::Settable, &[][..]),
        };
        let pointer = |number: u32, has_target: bool| match has_target {
            true => TARGET + 4 * number,
            false => 0,
        };
        let array = |fields: Fields, bytes: &[u8]| match bytes {
            [] => fields,
            bytes => fields.half(bytes.len() as u32).bytes(bytes),
        };
        let object = Fields::default()
            .half(0)
            .half(pointer(0, true))
            .half(self.table as u32)
            .short(MODULE_LEN)
            .short(NAMED_BY_GUID)
            .short(NAMED_BY_GUID)
            .until(GUID_AT)
            .bytes(&self.module.to_guid());
        let key = object
            .half(pointer(1, !self.key.is_empty()))
            .half(self.key.len() as u32);
        let change = array(key, &self.key)
            .short(group.number())
            .half(pointer(2, !data.is_empty()))
            .half(data.len() as u32)
            .half(0);
        array(change, data)
            .half(ALL_COMPARTMENTS)
            .short(kind)
            .into_bytes()
    }
}

struct Service {
    message: u64,
    binding: u64,
    interface: u64,
    take_buffer: u64,
    exchange: u64,
    free_buffer: u64,
}

const INTERFACE: Guid = Guid::new("7ea70bcf-48af-4f6a-8968-6a440754d5fa");
const MESSAGE_LEN: usize = 0x50;

fn rpc_status(answer: u64) -> Result<(), NtStatus> {
    match answer as u32 {
        0 => Ok(()),
        error => {
            tracing::debug!(error, "service of network refuses");
            Err(NtStatus::UNSUCCESSFUL)
        }
    }
}

impl Service {
    fn find() -> Result<Self, NtStatus> {
        const NDR: Guid = Guid::new("8a885d04-1ceb-11c9-9fe8-08002b104860");
        const INTERFACE_LEN: u32 = 0x60;
        let calls = UserCalls::new()?;
        let runtime = calls.load("rpcrt4.dll")?;
        let interface = Fields::default()
            .half(INTERFACE_LEN)
            .bytes(&INTERFACE.0)
            .short(1)
            .short(0)
            .bytes(&NDR.0)
            .short(2)
            .short(0)
            .until(INTERFACE_LEN as usize);
        let (text, binding) = (calls.space(8)?, calls.space(8)?);
        let arguments = [0, calls.text("ncalrpc")?, 0, 0, 0, text];
        rpc_status(calls.call(runtime, "RpcStringBindingComposeW", &arguments)?)?;
        let arguments = [User::new(text).read()?, binding];
        rpc_status(calls.call(runtime, "RpcBindingFromStringBindingW", &arguments)?)?;
        Ok(Self {
            message: calls.space(MESSAGE_LEN)?,
            binding: User::new(binding).read()?,
            interface: calls.bytes(&interface.into_bytes())?,
            take_buffer: calls.address(runtime, "I_RpcGetBuffer")?,
            exchange: calls.address(runtime, "I_RpcSendReceive")?,
            free_buffer: calls.address(runtime, "I_RpcFreeBuffer")?,
        })
    }

    fn tell(&self, news: &News) -> Result<(), NtStatus> {
        const LITTLE_ENDIAN: u32 = 0x10;
        const BUFFER_AT: u64 = 0x10;
        const PARAMETER_CHANGE: u32 = 8;
        const HAS_FLAGS: u32 = 0x8000;
        let bytes = news.marshal();
        let message = Fields::default()
            .word(self.binding)
            .half(LITTLE_ENDIAN)
            .word(0)
            .half(bytes.len() as u32)
            .half(PARAMETER_CHANGE | HAS_FLAGS)
            .word(0)
            .word(self.interface)
            .until(MESSAGE_LEN);
        User::new(self.message).write_all(&message.into_bytes())?;
        let buffer = || User::<u64>::new(self.message + BUFFER_AT).read();
        rpc_status(call_function(self.take_buffer, &[self.message])?)?;
        User::new(buffer()?).write_all(&bytes)?;
        rpc_status(call_function(self.exchange, &[self.message])?)?;
        let answer = User::<u32>::new(buffer()?).read()?;
        call_function(self.free_buffer, &[self.message])?;
        rpc_status(answer.into())
    }
}

fn follow() -> io::Result<()> {
    const NAME: &str = "rikka-nt-network";
    let groups = super::GROUPS | libc::RTMGRP_NEIGH;
    let file = links::open(groups as u32)?;
    let listen = move || {
        let mut message = vec![0; 32 << 10];
        loop {
            match links::receive(&file, &mut message) {
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) if error.raw_os_error() == Some(libc::ENOBUFS) => {}
                Err(error) => {
                    tracing::error!("lost track of network: {error}");
                    return;
                }
            }
            Session::current().network.note_change();
        }
    };
    let builder = std::thread::Builder::new().name(NAME.to_owned());
    rikka_nt_shared::spawn(builder, listen).map(drop)
}

fn tell() -> u32 {
    Process::current().speak_as_kernel();
    let network = &Session::current().network;
    let Err(status) = tell_changes(network);
    network.lose_teller();
    status.0
}

fn tell_changes(network: &NetworkState) -> Result<Infallible, NtStatus> {
    follow().map_err(|error| {
        tracing::error!("failed to follow network: {error}");
        NtStatus::UNSUCCESSFUL
    })?;
    let service = Service::find().inspect_err(|status| {
        tracing::error!(%status, "failed to reach service of network");
    })?;
    let mut seen = 0;
    loop {
        for news in network.news() {
            tracing::debug!(module = ?news.module, news.table, "network changed");
            if let Err(status) = service.tell(&news) {
                tracing::debug!(module = ?news.module, news.table, %status, "nobody hears of change");
            }
        }
        network.wait_for_change(&mut seen);
    }
}
