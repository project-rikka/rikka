use rikka_nt_abi::{Handle, NtStatus};
use rikka_nt_kernel::subsystem::{DONE, Reply, User, is_own_process};

use crate::adapter::Adapter;
use crate::gpu::Gpu;

const ADAPTER: u32 = 0;
const PROCESS: u32 = 1;
const PROCESS_ADAPTER: u32 = 2;
const SEGMENT: u32 = 3;
const PROCESS_SEGMENT: u32 = 4;
const NODE: u32 = 5;
const PROCESS_NODE: u32 = 6;
const SOURCE: u32 = 7;
const PROCESS_SOURCE: u32 = 8;
const PHYSICAL_ADAPTER: u32 = 10;

const PROCESS_AT: usize = 2;
const RESULT_AT: usize = 24;
const RESULT_WORDS: usize = 97;
const ASKED_AT: usize = 800;

const NODES: u64 = 1;
const SEGMENTS: [bool; 2] = [true, false];

fn segment(id: u32) -> Result<bool, NtStatus> {
    let is_own = SEGMENTS.get(id as usize).copied();
    is_own.ok_or(NtStatus::INVALID_PARAMETER)
}

pub(crate) fn query(request: User<u64>) -> Reply {
    let head = request.read()?;
    let kind = head as u32;
    let high = request.at(1).read()? as u32;
    let identifier = [(head >> 32) as u32, high];
    let adapter = Adapter::from_identifier(identifier).ok_or(NtStatus::INVALID_PARAMETER)?;
    let asked = || request.byte_offset(ASKED_AT).cast::<u32>().read();
    let gpu = Gpu::current().ok_or(NtStatus::NOT_FOUND)?;
    let mut result = [0u64; RESULT_WORDS];
    match kind {
        ADAPTER => {
            if adapter == Adapter::Card {
                result[0] = SEGMENTS.len() as u64 | NODES << 32;
            }
            result[1] = u64::from(adapter.source_count());
        }
        SEGMENT => {
            let is_own = segment(asked()?)?;
            let (local, shared) = gpu.memory_sizes();
            let size = if is_own { local } else { shared };
            let (budget, used) = gpu.memory_use(is_own);
            let committed = size.saturating_sub(budget) + used;
            result[0] = size;
            result[1] = committed;
            result[2] = committed;
            result[5] = u64::from(!is_own);
        }
        PROCESS_SEGMENT => {
            let is_own = segment(asked()?)?;
            let process = Handle(request.at(PROCESS_AT).read()?);
            if is_own_process(process)? {
                result[0] = gpu.memory_use(is_own).1;
            }
        }
        PROCESS | PROCESS_ADAPTER | NODE | PROCESS_NODE | SOURCE | PROCESS_SOURCE
        | PHYSICAL_ADAPTER => {}
        _ => return Err(NtStatus::NOT_SUPPORTED),
    }
    request
        .byte_offset(RESULT_AT)
        .cast::<u64>()
        .write_all(&result)?;
    DONE
}
