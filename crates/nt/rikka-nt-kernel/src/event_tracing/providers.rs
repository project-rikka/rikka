use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;

use rikka_nt_etl::{Enabled, Event as Traced, Wish};
use rikka_nt_shared::Mutex;

use super::narration;
use crate::objects::{Event, Object};
use crate::process::Process;
use crate::session::Session;

pub(crate) const PACKET_LEN: usize = 0x78;
const INDEX_AT: usize = 0x18;
const ENABLED_AT: usize = 0x48;

#[derive(Debug, Default)]
struct Provider {
    enabled: BTreeMap<u16, Enabled>,
    writers: Vec<Writer>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Writer {
    process: u32,
    index: u32,
}

#[derive(Debug, Default)]
struct Notices {
    event: Option<Arc<Object>>,
    packets: VecDeque<Vec<u8>>,
}

#[derive(Debug, Default)]
pub(crate) struct Providers {
    known: Mutex<HashMap<[u8; 16], Provider>>,
    notices: Mutex<HashMap<u32, Notices>>,
}

#[derive(Debug)]
pub(crate) struct Registration {
    pub(crate) provider: [u8; 16],
    writer: Writer,
}

impl Provider {
    fn joined(&self) -> [u8; Enabled::LEN] {
        let first = self.enabled.keys().next().copied().unwrap_or_default();
        let wanted = self.enabled.values().copied().chain(narration::wish());
        let joined = wanted.reduce(Enabled::joined);
        joined.map_or(Wish::Disable, Wish::Enable).bytes(first)
    }

    fn notices(&self, provider: [u8; 16], wish: [u8; Enabled::LEN]) -> Vec<(u32, Vec<u8>)> {
        let writers = self.writers.iter();
        writers
            .map(|writer| (writer.process, writer.packet(provider, wish)))
            .collect()
    }
}

impl Writer {
    fn packet(self, provider: [u8; 16], wish: [u8; Enabled::LEN]) -> Vec<u8> {
        const IS_ENABLING: u32 = 3;
        const TARGET_AT: usize = 0x20;
        const SOURCE_AT: usize = 0x24;
        const PROVIDER_AT: usize = 0x28;
        let mut packet = vec![0; PACKET_LEN];
        let mut put = |at: usize, bytes: &[u8]| packet[at..at + bytes.len()].copy_from_slice(bytes);
        put(0, &IS_ENABLING.to_le_bytes());
        put(4, &(PACKET_LEN as u32).to_le_bytes());
        put(INDEX_AT, &self.index.to_le_bytes());
        put(TARGET_AT, &self.process.to_le_bytes());
        put(SOURCE_AT, &Process::current().id().to_le_bytes());
        put(PROVIDER_AT, &provider);
        put(ENABLED_AT, &wish);
        packet
    }
}

impl Providers {
    pub(crate) fn register(&self, provider: [u8; 16], index: u32) -> (Registration, Vec<u8>) {
        let writer = Writer {
            process: Process::current().id(),
            index,
        };
        let mut known = self.known.lock();
        let entry = known.entry(provider).or_default();
        entry.writers.push(writer);
        let packet = writer.packet(provider, entry.joined());
        (Registration { provider, writer }, packet)
    }

    fn unregister(&self, registration: &Registration) {
        let mut known = self.known.lock();
        let Some(provider) = known.get_mut(&registration.provider) else {
            return;
        };
        let place = provider
            .writers
            .iter()
            .position(|writer| *writer == registration.writer);
        if let Some(place) = place {
            provider.writers.swap_remove(place);
        }
        if provider.writers.is_empty() && provider.enabled.is_empty() {
            known.remove(&registration.provider);
        }
    }

    pub(crate) fn tell_wish(&self, provider: [u8; 16], collector: u16, wish: Wish) {
        let mut known = self.known.lock();
        let entry = known.entry(provider).or_default();
        match wish {
            Wish::Enable(wanted) => {
                entry.enabled.insert(collector, wanted);
            }
            Wish::Disable => {
                entry.enabled.remove(&collector);
            }
            Wish::Capture(_) => {}
        }
        let told = match wish {
            Wish::Capture(_) => wish.bytes(collector),
            Wish::Enable(_) | Wish::Disable => entry.joined(),
        };
        let packets = entry.notices(provider, told);
        drop(known);
        self.tell(packets);
    }

    pub(super) fn forget_collector(&self, collector: u16) {
        let mut known = self.known.lock();
        let mut packets = Vec::new();
        for (provider, entry) in known.iter_mut() {
            if entry.enabled.remove(&collector).is_some() {
                packets.extend(entry.notices(*provider, entry.joined()));
            }
        }
        known.retain(|_, entry| !entry.writers.is_empty() || !entry.enabled.is_empty());
        drop(known);
        self.tell(packets);
    }

    fn tell(&self, packets: Vec<(u32, Vec<u8>)>) {
        let mut notices = self.notices.lock();
        for (process, packet) in packets {
            let notices = notices.entry(process).or_default();
            notices.packets.push_back(packet);
            if let Some(event) = &notices.event
                && let Err(status) = event.expect::<Event>().and_then(Event::set)
            {
                tracing::debug!(%status, "failed to tell provider");
            }
        }
    }

    pub(crate) fn tell_through(&self, event: Arc<Object>) {
        let process = Process::current().id();
        self.notices.lock().entry(process).or_default().event = Some(event);
    }

    pub(crate) fn next_notice(&self) -> Option<(Vec<u8>, bool)> {
        let mut notices = self.notices.lock();
        let packets = &mut notices.get_mut(&Process::current().id())?.packets;
        let packet = packets.pop_front()?;
        Some((packet, !packets.is_empty()))
    }

    pub(crate) fn list(&self) -> Vec<[u8; 16]> {
        self.known.lock().keys().copied().collect()
    }

    pub(crate) fn describe(&self, provider: [u8; 16]) -> Option<Vec<u8>> {
        const INSTANCE_LEN: usize = 0x10;
        let known = self.known.lock();
        let provider = known.get(&provider)?;
        let wishes: Vec<u8> = provider
            .enabled
            .iter()
            .flat_map(|(collector, wanted)| Wish::Enable(*wanted).bytes(*collector))
            .collect();
        let mut described = [provider.writers.len() as u32, 0]
            .map(u32::to_le_bytes)
            .concat();
        for (index, writer) in provider.writers.iter().enumerate() {
            let next = match index + 1 < provider.writers.len() {
                true => INSTANCE_LEN + wishes.len(),
                false => 0,
            };
            for field in [
                next as u32,
                provider.enabled.len() as u32,
                writer.process,
                0,
            ] {
                described.extend(field.to_le_bytes());
            }
            described.extend(&wishes);
        }
        Some(described)
    }

    pub(crate) fn forget_process(&self, process: u32) {
        self.notices.lock().remove(&process);
    }

    pub(super) fn collectors_for(&self, provider: [u8; 16], event: &Traced) -> Vec<u16> {
        let known = self.known.lock();
        let enabled = known.get(&provider).map(|provider| &provider.enabled);
        enabled
            .into_iter()
            .flatten()
            .filter(|(_, enabled)| enabled.wants(event))
            .map(|(number, _)| *number)
            .collect()
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        Session::current().tracing.providers.unregister(self);
    }
}
