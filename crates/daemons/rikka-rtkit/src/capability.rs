use std::io;

use rustix::thread::{
    CapabilitySet, CapabilitySets, capabilities, clear_ambient_capability_set, set_capabilities,
};

/// Keeps `CAP_SYS_NICE` effective in the calling thread, and in the threads it starts, while
/// no program they start inherits it. Tells whether the process was granted it at all.
pub fn keep_sys_nice_to_this_process() -> io::Result<bool> {
    clear_ambient_capability_set()?;
    let sets = capabilities(None)?;
    let granted = sets.permitted.contains(CapabilitySet::SYS_NICE);
    let reduced = CapabilitySets {
        effective: match granted {
            true => sets.effective | CapabilitySet::SYS_NICE,
            false => sets.effective,
        },
        inheritable: CapabilitySet::empty(),
        ..sets
    };
    if reduced != sets {
        set_capabilities(None, reduced)?;
    }
    Ok(granted)
}

pub fn drop_sys_nice() -> io::Result<bool> {
    let sets = capabilities(None)?;
    if !sets.permitted.contains(CapabilitySet::SYS_NICE) {
        return Ok(false);
    }
    set_capabilities(
        None,
        CapabilitySets {
            effective: sets.effective.difference(CapabilitySet::SYS_NICE),
            permitted: sets.permitted.difference(CapabilitySet::SYS_NICE),
            inheritable: sets.inheritable.difference(CapabilitySet::SYS_NICE),
        },
    )?;
    Ok(true)
}
