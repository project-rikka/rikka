use std::sync::Arc;

use rikka_sysmon::gpu::{Adapter, Gpu};
use rikka_sysmon::{Probe, Snapshot, Topology};
use tasks_process::{Group, Processes};

#[derive(Clone, Debug, Default)]
pub(crate) struct Reading {
    pub(crate) machine: Snapshot,
    pub(crate) adapters: Vec<Adapter>,
    pub(crate) groups: Vec<Group>,
    pub(crate) topology: Arc<Topology>,
}

#[derive(Debug)]
pub(crate) struct Sampler {
    probe: Probe,
    gpu: Gpu,
    processes: Processes,
    topology: Arc<Topology>,
}

impl Sampler {
    pub(crate) fn new() -> Self {
        let probe = Probe::new();
        let topology = Arc::new(probe.topology().clone());
        Self {
            probe,
            gpu: Gpu::new(),
            processes: Processes::new(),
            topology,
        }
    }

    pub(crate) fn read(&mut self) -> Reading {
        let machine = self.probe.sample();
        let gpu = self.gpu.sample();
        Reading {
            groups: self.processes.sample(&gpu.processes),
            adapters: gpu.adapters,
            topology: Arc::clone(&self.topology),
            machine,
        }
    }
}
