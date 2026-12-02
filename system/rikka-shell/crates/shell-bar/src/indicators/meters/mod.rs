mod mark;
mod monitor;
mod panel;
mod reading;

pub(crate) use monitor::Monitor;
use rikka_ui::{Axis, Element, Label, MaterialSymbol, tr};

use crate::indicators::{Indicator, Kind, Shelf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Meter {
    Cpu,
    Memory,
    Gpu,
    Temperature,
    Disk,
    Network,
}

impl Meter {
    const ALL: [Meter; 6] = [
        Meter::Cpu,
        Meter::Memory,
        Meter::Gpu,
        Meter::Temperature,
        Meter::Disk,
        Meter::Network,
    ];

    fn kind(self) -> Kind {
        match self {
            Meter::Cpu => Kind::Cpu,
            Meter::Memory => Kind::Memory,
            Meter::Gpu => Kind::Gpu,
            Meter::Temperature => Kind::Temperature,
            Meter::Disk => Kind::Disk,
            Meter::Network => Kind::Network,
        }
    }

    fn symbol(self) -> MaterialSymbol {
        match self {
            Meter::Cpu => MaterialSymbol::MEMORY,
            Meter::Memory => MaterialSymbol::MEMORY_ALT,
            Meter::Gpu => MaterialSymbol::DEVELOPER_BOARD,
            Meter::Temperature => MaterialSymbol::THERMOSTAT,
            Meter::Disk => MaterialSymbol::HARD_DRIVE,
            Meter::Network => MaterialSymbol::SWAP_VERT,
        }
    }

    fn title(self) -> Label {
        match self {
            Meter::Cpu => tr!("shell.indicators.vitals.cpu"),
            Meter::Memory => tr!("shell.indicators.vitals.memory"),
            Meter::Gpu => tr!("shell.indicators.vitals.gpu"),
            Meter::Temperature => tr!("shell.indicators.vitals.temperature"),
            Meter::Disk => tr!("shell.indicators.vitals.disk"),
            Meter::Network => tr!("shell.indicators.vitals.network"),
        }
    }
}

pub(crate) struct Readout {
    meter: Meter,
    monitor: Monitor,
}

impl Readout {
    #[must_use]
    pub(crate) fn all(monitor: &Monitor) -> Vec<Readout> {
        Meter::ALL
            .into_iter()
            .map(|meter| Readout {
                meter,
                monitor: monitor.clone(),
            })
            .collect()
    }
}

impl Indicator for Readout {
    fn kind(&self) -> Kind {
        self.meter.kind()
    }

    fn mark(&self, axis: Axis) -> Option<Element> {
        self.monitor.read(|history| {
            let reading = reading::read(self.meter, history.vitals()?)?;
            Some(mark::view(self.meter, &reading, axis))
        })
    }

    fn panel(&self, shelf: &Shelf) -> Element {
        panel::view(self, shelf)
    }

    fn samples_vitals(&self) -> bool {
        true
    }
}

impl std::fmt::Debug for Readout {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Readout")
            .field("meter", &self.meter)
            .finish_non_exhaustive()
    }
}
