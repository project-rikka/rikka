mod collectors;
mod file;
pub(crate) mod narration;
mod providers;
mod reader;

use rikka_nt_etl::{Enabled, Event, Wish};

pub(crate) use collectors::{Clock, Collector, MOST_SESSIONS, Request, Settings, Statistics};
pub(crate) use providers::{PACKET_LEN, Registration};
pub(crate) use reader::{Connection, Place};

use collectors::Collectors;
use providers::Providers;

pub(crate) const ENDPOINT_TRIGGERS: [u8; 16] = [
    0x4d, 0xb2, 0xaa, 0x92, 0xa9, 0xd9, 0x60, 0x4a, 0x9f, 0x94, 0x20, 0x1f, 0xed, 0x3e, 0x3e, 0x88,
];

#[derive(Debug)]
pub(crate) struct Tracing {
    pub(crate) collectors: Collectors,
    pub(crate) providers: Providers,
}

impl Tracing {
    pub(crate) fn new() -> Self {
        const KERNEL: u16 = 1;
        let providers = Providers::default();
        providers.tell_wish(ENDPOINT_TRIGGERS, KERNEL, Wish::Enable(Enabled::ALL));
        Self {
            collectors: Collectors::default(),
            providers,
        }
    }

    pub(crate) fn stop(&self, collector: &Collector) {
        self.collectors.remove(collector);
        self.providers.forget_collector(collector.number);
        collector.stop();
    }

    pub(crate) fn write(&self, event: &Event, provider: [u8; 16]) {
        for number in self.providers.collectors_for(provider, event) {
            if let Some(collector) = self.collectors.numbered(number) {
                collector.write(event);
            }
        }
    }
}
