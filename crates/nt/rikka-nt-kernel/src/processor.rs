use std::arch::x86_64::{__cpuid_count, _xgetbv};
use std::fs;
use std::sync::OnceLock;

use rikka_nt_counters::Times;
use rikka_nt_processor::{Abilities, Leaves, Registers, Virtualization, Way, Weaknesses};

use crate::topology::Topology;
use crate::{Error, Result};

const HWCAP2_FSGSBASE: usize = 1 << 1;

fn opens_segment_bases() -> bool {
    rustix::param::linux_hwcap().1 & HWCAP2_FSGSBASE != 0
}

pub(crate) fn expect_needed() -> Result<()> {
    if opens_segment_bases() {
        return Ok(());
    }
    let missing = "the processor or Linux does not let programs set segment bases (FSGSBASE)";
    Err(Error::Refused(missing.to_owned()))
}

pub(crate) fn times() -> Vec<Times> {
    let text = fs::read_to_string("/proc/stat").unwrap_or_default();
    let topology = Topology::current();
    let mut all = vec![Times::default(); topology.processor_count() as usize];
    for (host, times) in text.lines().filter_map(Times::read) {
        if let Some(number) = topology.number(host) {
            all[number as usize] = times;
        }
    }
    all
}

#[target_feature(enable = "xsave")]
fn enabled_registers() -> u64 {
    unsafe { _xgetbv(0) }
}

pub(crate) fn kept_registers() -> u64 {
    if is_x86_feature_detected!("xsave") {
        unsafe { enabled_registers() }
    } else {
        0
    }
}

fn leaves() -> Leaves<impl Fn(u32, u32) -> Registers> {
    Leaves::new(|leaf, part| {
        let told = __cpuid_count(leaf, part);
        Registers {
            eax: told.eax,
            ebx: told.ebx,
            ecx: told.ecx,
            edx: told.edx,
        }
    })
}

pub(crate) fn abilities() -> &'static Abilities {
    static ABILITIES: OnceLock<Abilities> = OnceLock::new();
    ABILITIES.get_or_init(|| {
        let information = fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
        let way = Way {
            kept_registers: kept_registers(),
            opens_segment_bases: opens_segment_bases(),
            tells_numbers: Topology::current().has_numbers_of_host(),
            virtualization: Virtualization::read(&information),
        };
        let abilities = Abilities::find(&leaves(), way);
        tracing::debug!(?way, ?abilities, "processors");
        abilities
    })
}

pub(crate) fn weaknesses() -> &'static Weaknesses {
    static WEAKNESSES: OnceLock<Weaknesses> = OnceLock::new();
    const REPORTS: &str = "/sys/devices/system/cpu/vulnerabilities";
    WEAKNESSES.get_or_init(|| {
        Weaknesses::find(&leaves(), |name| {
            fs::read_to_string(format!("{REPORTS}/{name}")).ok()
        })
    })
}
