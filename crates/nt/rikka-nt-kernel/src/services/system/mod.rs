pub(super) mod compatibility;
mod features;
mod firmware;
mod memory;
pub(super) mod processes;
mod processors;

use std::sync::OnceLock;

use rikka_nt_abi::memory::{
    ALLOCATION_GRANULARITY, HIGHEST_USER_ADDRESS, LOWEST_USER_ADDRESS, PAGE_SIZE,
};
use rikka_nt_abi::{Handle, NtStatus, UnicodeString, architecture};
use rikka_nt_image::Machine;

use super::arguments::{DONE, Reply};
use super::fields::Fields;
use super::object::process_of;
use super::room;
use crate::counter;
use crate::cpu::User;
use crate::devices::fill_random;
use crate::devices::network::physical_address;
use crate::drivers::{self, Module};
use crate::hardware::Processor;
use crate::processor::{abilities, weaknesses};
use crate::security::unique_id;
use crate::session::Session;
use crate::shared_data::{COUNTER_PAGE, interrupt_time, system_time};
use crate::signatures::are_checked;
use crate::time_zone::{Season, TimeZone};
use crate::topology::Topology;
pub(crate) use features::CHANGE_STAMP;
pub(super) use firmware::environment_value;
pub(crate) use firmware::smbios;
pub(crate) use memory::available_memory;
pub(super) use memory::partition as partition_memory;
use processes::Detail;

const KERNEL_ADDRESS: u64 = 0xffff_8000_0000_0000;
const NUMA_NODE_LIMIT: usize = 64;
const CACHE_LINE_LEN: u32 = 64;
const TIMER_RESOLUTION: u32 = 156_250;

mod class {
    pub(super) const BASIC: u32 = 0;
    pub(super) const PROCESSOR: u32 = 1;
    pub(super) const PERFORMANCE: u32 = 2;
    pub(super) const TIME_OF_DAY: u32 = 3;
    pub(super) const PROCESSES: u32 = 5;
    pub(super) const DEVICES: u32 = 7;
    pub(super) const PROCESSOR_PERFORMANCE: u32 = 8;
    pub(super) const FLAGS: u32 = 9;
    pub(super) const MODULES: u32 = 11;
    pub(super) const HANDLES: u32 = 16;
    pub(super) const PAGE_FILES: u32 = 18;
    pub(super) const FILE_CACHE: u32 = 21;
    pub(super) const INTERRUPTS: u32 = 23;
    pub(super) const DPC_BEHAVIOR: u32 = 24;
    pub(super) const TIME_ADJUSTMENT: u32 = 28;
    pub(super) const TRACING: u32 = 31;
    pub(super) const EXCEPTIONS: u32 = 33;
    pub(super) const KERNEL_DEBUGGER: u32 = 35;
    pub(super) const CONTEXT_SWITCHES: u32 = 36;
    pub(super) const REGISTRY_QUOTA: u32 = 37;
    pub(super) const TIME_ZONE: u32 = 44;
    pub(super) const LOOKASIDE: u32 = 45;
    pub(super) const KERNEL_START: u32 = 50;
    pub(super) const VERIFIER: u32 = 51;
    pub(super) const NUMA_PROCESSOR_MAP: u32 = 55;
    pub(super) const EXTENDED_PROCESSES: u32 = 57;
    pub(super) const SHARED_DATA_ALIGNMENT: u32 = 58;
    pub(super) const NUMA_MEMORY: u32 = 60;
    pub(super) const EMULATION_BASIC: u32 = 62;
    pub(super) const EMULATION_PROCESSOR: u32 = 63;
    pub(super) const EXTENDED_HANDLES: u32 = 64;
    pub(super) const OBJECT_SECURITY_MODE: u32 = 70;
    pub(super) const LOGICAL_PROCESSORS: u32 = 73;
    pub(super) const FIRMWARE_TABLES: u32 = 76;
    pub(super) const EXTENDED_MODULES: u32 = 77;
    pub(super) const FILE_CACHE_EXTENDED: u32 = 81;
    pub(super) const PROCESSOR_IDLE_CYCLES: u32 = 83;
    pub(super) const PROCESS_NAME: u32 = 88;
    pub(super) const BOOT_ENVIRONMENT: u32 = 90;
    pub(super) const HYPERVISOR: u32 = 91;
    pub(super) const COUNTER_PAGE: u32 = 197;
    pub(super) const MACHINE_TIME_ZONE: u32 = 93;
    pub(super) const DYNAMIC_TIME_ZONE: u32 = 102;
    pub(super) const CODE_INTEGRITY: u32 = 103;
    pub(super) const PROCESSOR_BRAND: u32 = 105;
    pub(super) const PROCESSOR_CYCLES: u32 = 108;
    pub(super) const NATIVE_BASIC: u32 = 114;
    pub(super) const BOOT_ENTROPY: u32 = 117;
    pub(super) const BASIC_PERFORMANCE: u32 = 123;
    pub(super) const COUNTER_BIAS: u32 = 124;
    pub(super) const LICENSED_POLICY: u32 = 134;
    pub(super) const SECURE_BOOT: u32 = 145;
    pub(super) const FULL_PROCESSES: u32 = 148;
    pub(super) const KERNEL_DEBUGGER_EXTENDED: u32 = 149;
    pub(super) const PROCESSOR_FEATURES: u32 = 154;
    pub(super) const MANUFACTURING: u32 = 157;
    pub(super) const KERNEL_DEBUGGER_FLAGS: u32 = 163;
    pub(super) const CODE_INTEGRITY_POLICY: u32 = 164;
    pub(super) const ISOLATED_USER_MODE: u32 = 165;
    pub(super) const VSM_PROTECTION: u32 = 169;
    pub(super) const CPU_SETS: u32 = 175;
    pub(super) const PROCESSOR_ARCHITECTURES: u32 = 181;
    pub(super) const MEMORY_USAGE: u32 = 182;
    pub(super) const CODE_INTEGRITY_POLICIES: u32 = 189;
    pub(super) const FLUSH: u32 = 192;
    pub(super) const PROCESSOR_IDLE_MASK: u32 = 193;
    pub(super) const ADDRESS_SHADOW: u32 = 196;
    pub(super) const SPECULATION_CONTROL: u32 = 201;
    pub(super) const LEAP_SECONDS: u32 = 206;
    pub(super) const FLAGS_EXTENDED: u32 = 207;
    pub(super) const SHADOW_STACKS: u32 = 221;
    pub(super) const PROCESSOR_ARCHITECTURES_AGAIN: u32 = 230;
    pub(super) const PROCESSES_BRIEFLY: u32 = 252;
    pub(super) const COUNTS: u32 = 253;
}

pub(super) fn query_performance_counter(counter: User<i64>, frequency: User<u64>) -> Reply {
    counter.write(counter::value())?;
    if let Some(frequency) = frequency.given() {
        frequency.write(counter::FREQUENCY)?;
    }
    DONE
}

fn processor_count() -> usize {
    Topology::current().processor_count() as usize
}

fn basic() -> Fields {
    let pages = memory::Usage::now().total as u32;
    Fields::default()
        .half(0)
        .half(TIMER_RESOLUTION)
        .half(PAGE_SIZE as u32)
        .half(pages)
        .half(1)
        .half(pages)
        .half(ALLOCATION_GRANULARITY as u32)
        .word(LOWEST_USER_ADDRESS as u64)
        .word(HIGHEST_USER_ADDRESS as u64)
        .word(Topology::current().processors())
        .word(processor_count() as u64)
}

fn processor(architecture: u16) -> Fields {
    let processor = Processor::current();
    Fields::default()
        .short(architecture)
        .short(processor.family as u16)
        .short(processor.revision() as u16)
        .short(processor_count() as u16)
        .half(abilities().kernel() as u32)
}

fn time_of_day() -> Fields {
    let zone = TimeZone::current();
    let now = system_time();
    Fields::default()
        .word((now - interrupt_time() as i64) as u64)
        .word(now as u64)
        .word(zone.active_bias_in_ticks() as u64)
        .half(zone.id())
        .half(0)
        .word(0)
        .word(0)
}

fn time_zone(is_dynamic: bool) -> Fields {
    const NAME_LEN: usize = 32;
    const KEY_LEN: usize = 128;
    let zone = TimeZone::current();
    let text = |fields: Fields, text: &str, len: usize| {
        let units = text
            .encode_utf16()
            .take(len - 1)
            .chain(std::iter::repeat(0));
        units.take(len).fold(fields, Fields::short)
    };
    let season = |fields: Fields, season: &Season| {
        let [year, month, weekday, day, hour, minute, second, millisecond] = season.start;
        let start = [year, month, day, hour, minute, second, millisecond, weekday];
        let fields = text(fields, &season.name, NAME_LEN);
        start
            .into_iter()
            .fold(fields, Fields::short)
            .half(season.bias as u32)
    };
    let fields = Fields::default().half(zone.bias as u32);
    let fields = season(season(fields, &zone.standard), &zone.daylight);
    if is_dynamic {
        text(fields, &zone.key, KEY_LEN).half(0)
    } else {
        fields
    }
}

fn no_debugger() -> Fields {
    Fields::default().byte(0).byte(1)
}

fn code_integrity() -> Fields {
    const LEN: u32 = 8;
    const ENABLED: u32 = 1;
    let options = if are_checked() { ENABLED } else { 0 };
    Fields::default().half(LEN).half(options)
}

fn speculation_control() -> Fields {
    let [first, second] = weaknesses().control;
    Fields::default().half(first).half(second)
}

fn architectures(
    from: User<u32>,
    from_len: u32,
    to: User<u8>,
    len: u32,
    returned: User<u32>,
) -> Reply {
    const KERNEL_MODE: u32 = 1 << 16;
    const USER_MODE: u32 = 1 << 17;
    const NATIVE: u32 = 1 << 18;
    const OF_PROCESS: u32 = 1 << 19;
    const GUEST: u32 = 1 << 20;
    if (from_len as usize) < size_of::<Handle>() {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    let of_process = match from.cast::<Handle>().read()? {
        Handle(0) => None,
        handle => Some(match process_of(handle)?.narrow {
            Some(_) => Machine::X86,
            None => Machine::X64,
        }),
    };
    let describe = |machine: Machine, abilities: u32| {
        let of_process = if of_process == Some(machine) {
            OF_PROCESS
        } else {
            0
        };
        u32::from(machine.code()) | abilities | of_process
    };
    Fields::default()
        .half(describe(Machine::X64, KERNEL_MODE | USER_MODE | NATIVE))
        .half(describe(Machine::X86, USER_MODE | GUEST))
        .half(0)
        .reply_to_buffer(to, len, returned)
}

fn boot_environment() -> Fields {
    const BIOS: u32 = 1;
    const UEFI: u32 = 2;
    let kind = if firmware::is_uefi() { UEFI } else { BIOS };
    Fields::default().bytes(&[0; 16]).half(kind).word(0)
}

fn reply_bytes(bytes: &[u8], to: User<u8>, len: u32, returned: User<u32>) -> Reply {
    Fields::default().bytes(bytes).reply(to, len, returned)
}

fn reply_numa_map(first_node: u64, to: User<u8>, len: u32, returned: User<u32>) -> Reply {
    const HIGHEST_NODE_LEN: u32 = 4;
    if len < HIGHEST_NODE_LEN {
        return Err(NtStatus::INFO_LENGTH_MISMATCH);
    }
    let map = Fields::default().word(0).word(first_node);
    let map = (0..NUMA_NODE_LIMIT * 2 - 1).fold(map, |map, _| map.word(0));
    let (_, written) = map.reply_partly(to, len)?;
    if let Some(returned) = returned.given() {
        returned.write(written as u32)?;
    }
    DONE
}

fn process_name(to: User<u8>, returned: User<u32>) -> Reply {
    const LEN: u32 = 0x18;
    let [id, sizes, buffer] = to.cast::<[u64; 3]>().read()?;
    let name = processes::image_name(id as u32)?;
    let units = name.encode_utf16().chain([0]).collect::<Vec<_>>();
    let len = units.len() as u64 * 2;
    let room = sizes >> 16 & 0xffff;
    if let Some(returned) = returned.given() {
        returned.write(LEN)?;
    }
    if room < len {
        to.cast::<[u64; 3]>().write([id, len << 16, buffer])?;
        return Err(NtStatus::INFO_LENGTH_MISMATCH);
    }
    User::new(buffer).write_all(&units)?;
    to.cast::<[u64; 3]>()
        .write([id, len << 16 | (len - 2), buffer])?;
    DONE
}

pub(super) fn query_extended(
    class: u32,
    from: User<u32>,
    from_len: u32,
    to: User<u8>,
    len: u32,
    returned: User<u32>,
) -> Reply {
    const LOGICAL_PROCESSOR_AND_GROUP: u32 = 107;
    const FEATURE: u32 = 210;
    const FEATURE_SECTIONS: u32 = 211;
    touch(class, to, len, returned)?;
    match class {
        LOGICAL_PROCESSOR_AND_GROUP => processors::query(from, from_len, to, len, returned),
        FEATURE => features::query(from, from_len, to, len, returned),
        FEATURE_SECTIONS => Err(NtStatus::INVALID_INFO_CLASS),
        class::PROCESSOR_ARCHITECTURES | class::PROCESSOR_ARCHITECTURES_AGAIN => {
            architectures(from, from_len, to, len, returned)
        }
        class::PROCESSOR_PERFORMANCE
        | class::LOGICAL_PROCESSORS
        | class::INTERRUPTS
        | class::PROCESSOR_IDLE_CYCLES
        | class::PROCESSOR_CYCLES
        | class::CPU_SETS => query(class, to, len, returned),
        _ => {
            tracing::debug!(class, "unknown extended system information");
            Err(NtStatus::INVALID_INFO_CLASS)
        }
    }
}

fn touch(class: u32, to: User<u8>, len: u32, returned: User<u32>) -> Result<(), NtStatus> {
    const BYTES: [u32; 9] = [35, 145, 147, 149, 158, 163, 169, 202, 227];
    const CALL_TIMES: u32 = 12;
    let alignment = match class {
        CALL_TIMES => 8,
        class if BYTES.contains(&class) => 1,
        _ => 4,
    };
    room::touch(to, len.into(), alignment)?;
    room::touch_len(returned)
}

pub(super) fn query(class: u32, to: User<u8>, len: u32, returned: User<u32>) -> Reply {
    touch(class, to, len, returned)?;
    let at = to.address();
    let fields = match class {
        class::BASIC | class::EMULATION_BASIC | class::NATIVE_BASIC => basic(),
        class::PROCESSOR => processor(architecture::X64),
        class::EMULATION_PROCESSOR => processor(architecture::X86),
        class::PERFORMANCE => {
            const LEAST: u32 = 0x138;
            let mut bytes = memory::performance().into_bytes();
            if len >= LEAST {
                bytes.truncate(len as usize);
            }
            return reply_bytes(&bytes, to, len, returned);
        }
        class::TIME_OF_DAY => {
            let mut bytes = time_of_day().into_bytes();
            bytes.truncate(len as usize);
            return reply_bytes(&bytes, to, len, returned);
        }
        class::PROCESSES => {
            let list = processes::list(at, Detail::Plain);
            return reply_bytes(&list, to, len, returned);
        }
        class::EXTENDED_PROCESSES => {
            let list = processes::list(at, Detail::Extended);
            return reply_bytes(&list, to, len, returned);
        }
        class::FULL_PROCESSES => {
            let list = processes::list(at, Detail::Full);
            return reply_bytes(&list, to, len, returned);
        }
        class::PROCESSES_BRIEFLY => {
            return reply_bytes(&processes::list_briefly(at), to, len, returned);
        }
        class::TRACING => return super::trace_information::query(to, len, returned),
        class::COUNTS => processes::counts(),
        class::LICENSED_POLICY => return Err(NtStatus::OBJECT_NAME_NOT_FOUND),
        class::DEVICES => Fields::default()
            .half(1)
            .half(0)
            .half(0)
            .half(0)
            .half(0)
            .half(0),
        class::PROCESSOR_PERFORMANCE => processors::performance(),
        class::FLAGS => Fields::default().half(0),
        class::FLAGS_EXTENDED | class::PROCESSOR_IDLE_MASK => Fields::default().word(0),
        class::MODULES => modules(),
        class::EXTENDED_MODULES => extended_modules(),
        class::BOOT_ENTROPY if drivers::is_host() => boot_entropy()?,
        class::HANDLES => processes::handles(false),
        class::EXTENDED_HANDLES => processes::handles(true),
        class::PAGE_FILES => match memory::page_file(at) {
            Some(file) => file,
            None => {
                if let Some(returned) = returned.given() {
                    returned.write(0)?;
                }
                return DONE;
            }
        },
        class::FILE_CACHE | class::FILE_CACHE_EXTENDED => memory::file_cache(),
        class::INTERRUPTS => (0..processor_count()).fold(Fields::default(), |fields, _| {
            fields
                .half(0)
                .half(0)
                .half(0)
                .half(TIMER_RESOLUTION)
                .half(0)
                .half(0)
        }),
        class::DPC_BEHAVIOR => Fields::default().half(0).half(4).half(3).half(20).half(0),
        class::TIME_ADJUSTMENT => Fields::default()
            .half(TIMER_RESOLUTION)
            .half(TIMER_RESOLUTION)
            .half(1),
        class::EXCEPTIONS => Fields::default().word(0).word(0),
        class::KERNEL_DEBUGGER => no_debugger(),
        class::KERNEL_DEBUGGER_EXTENDED => Fields::default().byte(0).byte(0).byte(0),
        class::KERNEL_DEBUGGER_FLAGS => Fields::default().byte(0),
        class::CONTEXT_SWITCHES => (0..12).fold(Fields::default(), |fields, _| fields.half(0)),
        class::REGISTRY_QUOTA => Fields::default().half(u32::MAX).half(0).word(u64::MAX),
        class::TIME_ZONE | class::MACHINE_TIME_ZONE => time_zone(false),
        class::DYNAMIC_TIME_ZONE => time_zone(true),
        class::LOOKASIDE | class::CODE_INTEGRITY_POLICIES => Fields::default(),
        class::KERNEL_START => Fields::default().word(KERNEL_ADDRESS),
        class::VERIFIER => return Err(NtStatus::NOT_SUPPORTED),
        class::NUMA_PROCESSOR_MAP => {
            let processors = Topology::current().processors();
            return reply_numa_map(processors, to, len, returned);
        }
        class::NUMA_MEMORY => {
            let bytes = memory::Usage::now().available * PAGE_SIZE as u64;
            return reply_numa_map(bytes, to, len, returned);
        }
        class::SHARED_DATA_ALIGNMENT => Fields::default().half(CACHE_LINE_LEN),
        class::OBJECT_SECURITY_MODE => Fields::default().half(1),
        class::LOGICAL_PROCESSORS => processors::relations(),
        class::FIRMWARE_TABLES => return firmware::query(to, len, returned),
        class::PROCESSOR_IDLE_CYCLES => processors::idle_cycles(),
        class::PROCESSOR_CYCLES => processors::cycles(),
        class::PROCESS_NAME => return process_name(to, returned),
        class::BOOT_ENVIRONMENT => boot_environment(),
        class::COUNTER_PAGE => Fields::default().word(COUNTER_PAGE.into()),
        class::HYPERVISOR => Fields::default().half(0).half(0),
        class::CODE_INTEGRITY => code_integrity(),
        class::PROCESSOR_BRAND => return processors::brand(to, len, returned),
        class::BASIC_PERFORMANCE => memory::basic_performance(),
        class::COUNTER_BIAS => Fields::default().half(1).half(1).word(0),
        class::SECURE_BOOT => firmware::secure_boot(),
        class::PROCESSOR_FEATURES => {
            let features = Fields::default().word(abilities().kernel());
            (0..3).fold(features, |fields, _| fields.word(0))
        }
        class::MANUFACTURING => Fields::default().half(0).short(0).short(0).half(0).word(0),
        class::CODE_INTEGRITY_POLICY => (0..4).fold(Fields::default(), |fields, _| fields.word(0)),
        class::ISOLATED_USER_MODE => Fields::default().word(0).word(0),
        class::VSM_PROTECTION => Fields::default().half(0),
        class::CPU_SETS => return processors::sets().reply_to_buffer(to, len, returned),
        class::MEMORY_USAGE => memory::usage(),
        class::FLUSH => Fields::default()
            .half(0)
            .half(CACHE_LINE_LEN)
            .word(0)
            .word(0)
            .word(0),
        class::ADDRESS_SHADOW => Fields::default().half(weaknesses().address_shadow),
        class::SHADOW_STACKS => Fields::default().half(0),
        class::SPECULATION_CONTROL => {
            let mut bytes = speculation_control().into_bytes();
            bytes.truncate((len as usize).max(4));
            return reply_bytes(&bytes, to, len, returned);
        }
        class::LEAP_SECONDS => Fields::default().half(0).half(0),
        class => {
            tracing::debug!(class, "unknown system information");
            return Err(NtStatus::INVALID_INFO_CLASS);
        }
    };
    fields.reply(to, len, returned)
}

pub(super) fn set(class: u32, _from: u64, _len: u32) -> Reply {
    const TIME_ADJUSTMENT: u32 = 28;
    tracing::debug!(class, "system setting has no effect");
    match class {
        class::FILE_CACHE | TIME_ADJUSTMENT => Err(NtStatus::PRIVILEGE_NOT_HELD),
        _ => DONE,
    }
}

pub(super) fn manage_hot_patch(_class: u32, _data: u64, _len: u32, _returned: u64) -> Reply {
    Err(NtStatus::NOT_SUPPORTED)
}

pub(super) fn query_debug_filter(_component: u32, _level: u32) -> Reply {
    DONE
}

pub(super) fn allocate_unique_id(id: User<u64>) -> Reply {
    id.write(unique_id())?;
    DONE
}

pub(super) fn query_time(time: User<i64>) -> Reply {
    time.write(system_time())?;
    DONE
}

pub(super) fn raise_hard_error(
    status: u32,
    count: u32,
    string_mask: u32,
    parameters: User<u64>,
    _options: u32,
    response: User<u32>,
) -> Reply {
    const RESPONSE_NOT_HANDLED: u32 = 1;
    let mut details = Vec::new();
    for index in 0..count.min(5) as usize {
        let value = parameters.at(index).read()?;
        if string_mask & 1 << index != 0 {
            details.push(crate::objects::read_text(User::<UnicodeString>::new(
                value,
            ))?);
        } else {
            details.push(format!("{:?}", NtStatus(value as u32)));
        }
    }
    crate::cpu::trace_caller(NtStatus(status));
    tracing::error!("hard error {}: {}", NtStatus(status), details.join(", "));
    response.write(RESPONSE_NOT_HANDLED)?;
    DONE
}

const UUID_NODE_LEN: usize = 6;

fn uuid_node() -> [u8; UUID_NODE_LEN] {
    static NODE: OnceLock<[u8; UUID_NODE_LEN]> = OnceLock::new();
    const IS_NO_CARD: u8 = 1;
    *NODE.get_or_init(|| {
        physical_address().unwrap_or_else(|| {
            let mut node = [0; UUID_NODE_LEN];
            node.copy_from_slice(&unique_id().to_be_bytes()[2..]);
            node[0] |= IS_NO_CARD;
            node
        })
    })
}

pub(super) fn allocate_uuids(
    time: User<u64>,
    count: User<u32>,
    sequence: User<u32>,
    seed: User<[u8; UUID_NODE_LEN]>,
) -> Reply {
    const EPOCH_DISTANCE: u64 = 5_748_192_000_000_000;
    const COUNT: u64 = 1000;
    let now = system_time() as u64 + EPOCH_DISTANCE;
    let start = Session::current().reserve_times(now, COUNT);
    time.write(start)?;
    count.write(COUNT as u32)?;
    sequence.write(1)?;
    seed.write(uuid_node())?;
    DONE
}

pub(super) fn set_uuid_seed(_seed: u64) -> Reply {
    DONE
}

pub(super) fn control_debugger(
    _command: u32,
    _from: u64,
    _from_len: u32,
    _to: u64,
    _len: u32,
    returned: User<u32>,
) -> Reply {
    const INACTIVE: NtStatus = NtStatus(0xc000_0354);
    if let Some(returned) = returned.given() {
        returned.write(0)?;
    }
    Err(INACTIVE)
}

pub(super) fn set_time(_to: u64, _previous: u64) -> Reply {
    const PRIVILEGE_NOT_HELD: NtStatus = NtStatus(0xc000_0061);
    Err(PRIVILEGE_NOT_HELD)
}

pub(super) fn display_string(text: User<UnicodeString>) -> Reply {
    let text = crate::objects::read_text(text)?;
    tracing::info!("{}", text.trim_end());
    DONE
}

pub(super) fn set_debug_filter(_component: u32, _level: u32, _is_set: u32) -> Reply {
    DONE
}

pub(super) fn count_boot() -> Reply {
    DONE
}

pub(super) fn load_driver(service: User<UnicodeString>) -> Reply {
    let service = crate::objects::read_text(service)?;
    let driver = service.rsplit('\\').next().unwrap_or_default();
    if crate::devices::is_built_in(driver) {
        return Err(ALREADY_LOADED);
    }
    crate::drivers::current().load(&service)?;
    Ok(NtStatus::SUCCESS)
}

const ALREADY_LOADED: NtStatus = NtStatus(0xc000_010e);

pub(super) fn unload_driver(service: User<UnicodeString>) -> Reply {
    let service = crate::objects::read_text(service)?;
    crate::drivers::current().unload(&service)?;
    Ok(NtStatus::SUCCESS)
}

fn module(fields: Fields, index: usize, module: &Module) -> Fields {
    const NAME_ROOM: usize = 256;
    let name_at = module.path.rfind('\\').map_or(0, |at| at + 1);
    let mut name = module.path.clone().into_bytes();
    name.resize(NAME_ROOM, 0);
    name[NAME_ROOM - 1] = 0;
    let index = index as u32;
    fields
        .word(0)
        .word(module.base)
        .word(module.base)
        .half(module.len as u32)
        .half(0)
        .half(index | index << 16)
        .half(1 | (name_at as u32) << 16)
        .bytes(&name)
}

fn modules() -> Fields {
    let modules = drivers::modules();
    let fields = Fields::default().half(modules.len() as u32).half(0);
    let numbered = modules.iter().enumerate();
    numbered.fold(fields, |fields, (index, known)| {
        module(fields, index, known)
    })
}

fn extended_modules() -> Fields {
    const LEN: u64 = 0x140;
    let modules = drivers::modules();
    let numbered = modules.iter().enumerate();
    let fields = numbered.fold(Fields::default(), |fields, (index, known)| {
        let stamp = known.stamp;
        module(fields.word(LEN), index, known)
            .half(stamp.checksum)
            .half(stamp.time)
            .word(stamp.preferred_base)
    });
    fields.word(0)
}

fn boot_entropy() -> Result<Fields, NtStatus> {
    const SOURCES_LEN: usize = 0x418;
    const SEED_LEN: usize = 48;
    const SOURCE_COUNT: u32 = 10;
    let mut seed = [0; SEED_LEN];
    fill_random(&mut seed)?;
    let sources = Fields::default().half(SOURCE_COUNT).until(SOURCES_LEN);
    Ok(sources.bytes(&seed))
}
