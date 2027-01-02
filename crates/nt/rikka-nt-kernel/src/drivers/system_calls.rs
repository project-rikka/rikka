use std::cell::Cell;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use rikka_nt_abi::{ClientId, Handle, NtStatus};
use rikka_nt_machine::Machine;
use rikka_nt_ring0_abi::{OrderKind, SYSTEM_CALLS, SYSTEM_HANDLES};
use rikka_nt_shared::Private;

use super::host::{self, failed};
use super::{objects, pages};
use crate::cpu::{Entry, Frame};
use crate::objects::{Event, Object};
use crate::process::Process;
use crate::services;
use crate::session::Session;
use crate::thread::current_thread_id;

const WORD: usize = 8;
const MOST_ARGUMENTS: usize = 12;
const MOST_LEN: usize = 16 << 20;
const INVALID_PARAMETER: NtStatus = NtStatus::INVALID_PARAMETER;

#[derive(Clone, Copy, Debug)]
enum Len {
    Of(usize),
    Given(usize),
    Pointed(usize),
    Times(usize, usize),
    Counted(usize, usize),
}

#[derive(Clone, Copy, Debug)]
enum Kind {
    Value,
    Held,
    Handles(usize),
    Made,
    Question,
    In(Len),
    Out(Len),
    Both(usize),
    Room(Len),
    Sid,
    Message,
    MessageRoom(usize),
    Extras,
    Text,
    TextRoom,
    Attributes,
    Descriptor,
}

use Kind::{
    Attributes, Both, Descriptor, Extras, Handles, Held, In, Made, Message, MessageRoom, Out,
    Question, Room, Sid, Text, TextRoom, Value,
};
use Len::{Counted, Given, Of, Pointed, Times};

const HANDLE: Kind = Made;
const BLOCK: Kind = Out(Of(16));
const NUMBER: Kind = Out(Of(4));
const OFFSET: Kind = In(Of(8));
const PORT: Kind = In(Of(72));

#[rustfmt::skip]
const SIGNATURES: &[(&str, bool, &[Kind])] = &[
    ("ZwAccessCheck", false, &[Descriptor, Held, Value, In(Of(16)), Out(Pointed(5)), Both(4), NUMBER, NUMBER]),
    ("ZwAccessCheckAndAuditAlarm", false, &[Text, Value, Text, Text, Descriptor, Value, In(Of(16)), Value, NUMBER, NUMBER, Out(Of(1))]),
    ("ZwAdjustPrivilegesToken", false, &[Held, Value, In(Counted(4, 12)), Value, Out(Given(3)), NUMBER]),
    ("ZwAlertThread", false, &[Held]),
    ("ZwAllocateLocallyUniqueId", false, &[Out(Of(8))]),
    ("ZwAllocateReserveObject", false, &[HANDLE, Attributes, Value]),
    ("ZwAllocateVirtualMemory", false, &[Held, Both(8), Value, Both(8), Value, Value]),
    ("ZwAllocateVirtualMemoryEx", false, &[Held, Both(8), Both(8), Value, Value, In(Times(6, 16)), Value]),
    ("ZwAlpcAcceptConnectPort", true, &[HANDLE, Held, Value, Attributes, PORT, Value, Message, Extras, Value]),
    ("ZwAlpcCancelMessage", false, &[Held, Value, In(Of(32))]),
    ("ZwAlpcConnectPort", true, &[HANDLE, Text, Attributes, PORT, Value, Sid, MessageRoom(7), Both(8), Extras, Extras, OFFSET]),
    ("ZwAlpcCreatePort", false, &[HANDLE, Attributes, PORT]),
    ("ZwAlpcCreateResourceReserve", false, &[Held, Value, Value, NUMBER]),
    ("ZwAlpcDeleteResourceReserve", false, &[Held, Value, Value]),
    ("ZwAlpcDisconnectPort", false, &[Held, Value]),
    ("ZwAlpcOpenSenderProcess", false, &[HANDLE, Held, Message, Value, Value, Attributes]),
    ("ZwAlpcOpenSenderThread", false, &[HANDLE, Held, Message, Value, Value, Attributes]),
    ("ZwAlpcQueryInformation", false, &[Held, Value, Room(Given(3)), Value, NUMBER]),
    ("ZwAlpcQueryInformationMessage", false, &[Held, Message, Value, Out(Given(4)), Value, NUMBER]),
    ("ZwAlpcSendWaitReceivePort", true, &[Held, Value, Message, Extras, MessageRoom(5), Both(8), Extras, OFFSET]),
    ("ZwAlpcSetInformation", false, &[Held, Value, In(Given(3)), Value]),
    ("ZwAssignProcessToJobObject", false, &[Held, Held]),
    ("ZwAssociateWaitCompletionPacket", false, &[Held, Held, Held, Value, Value, Value, Value, Out(Of(1))]),
    ("ZwCancelIoFile", false, &[Held, BLOCK]),
    ("ZwCancelIoFileEx", false, &[Held, Value, BLOCK]),
    ("ZwCancelTimer", false, &[Held, Out(Of(1))]),
    ("ZwCancelWaitCompletionPacket", false, &[Held, Value]),
    ("ZwClearEvent", false, &[Held]),
    ("ZwClose", false, &[Held]),
    ("ZwCloseObjectAuditAlarm", false, &[Text, Value, Value]),
    ("ZwCommitRegistryTransaction", false, &[Held, Value]),
    ("ZwCommitTransaction", false, &[Held, Value]),
    ("ZwCompareTokens", false, &[Held, Held, Out(Of(1))]),
    ("ZwConnectPort", true, &[HANDLE, Text, In(Of(12)), Value, Value, NUMBER, Value, NUMBER]),
    ("ZwCreateDirectoryObject", false, &[HANDLE, Value, Attributes]),
    ("ZwCreateEvent", false, &[HANDLE, Value, Attributes, Value, Value]),
    ("ZwCreateFile", true, &[HANDLE, Value, Attributes, BLOCK, OFFSET, Value, Value, Value, Value, In(Given(10)), Value]),
    ("ZwCreateIoCompletion", false, &[HANDLE, Value, Attributes, Value]),
    ("ZwCreateJobObject", false, &[HANDLE, Value, Attributes]),
    ("ZwCreateKey", false, &[HANDLE, Value, Attributes, Value, Text, Value, NUMBER]),
    ("ZwCreateKeyTransacted", false, &[HANDLE, Value, Attributes, Value, Text, Value, Held, NUMBER]),
    ("ZwCreateMutant", false, &[HANDLE, Value, Attributes, Value]),
    ("ZwCreateRegistryTransaction", false, &[HANDLE, Value, Attributes, Value]),
    ("ZwCreateSection", false, &[HANDLE, Value, Attributes, OFFSET, Value, Value, Held]),
    ("ZwCreateSectionEx", false, &[HANDLE, Value, Attributes, OFFSET, Value, Value, Held, In(Times(8, 16)), Value]),
    ("ZwCreateSemaphore", false, &[HANDLE, Value, Attributes, Value, Value]),
    ("ZwCreateSymbolicLinkObject", false, &[HANDLE, Value, Attributes, Text]),
    ("ZwCreateTimer", false, &[HANDLE, Value, Attributes, Value]),
    ("ZwCreateTransaction", false, &[HANDLE, Value, Attributes, In(Of(16)), Held, Value, Value, Value, OFFSET, Text]),
    ("ZwCreateWaitCompletionPacket", false, &[HANDLE, Value, Attributes]),
    ("ZwCreateWnfStateName", false, &[Out(Of(8)), Value, Value, Value, In(Of(16)), Value, Descriptor]),
    ("ZwDelayExecution", true, &[Value, OFFSET]),
    ("ZwDeleteFile", false, &[Attributes]),
    ("ZwDeleteKey", false, &[Held]),
    ("ZwDeleteValueKey", false, &[Held, Text]),
    ("ZwDeleteWnfStateData", false, &[In(Of(8)), Value]),
    ("ZwDeleteWnfStateName", false, &[In(Of(8))]),
    ("ZwDeviceIoControlFile", true, &[Held, Held, Value, Value, BLOCK, Value, Question, Value, Out(Given(9)), Value]),
    ("ZwDisplayString", false, &[Text]),
    ("ZwDuplicateObject", false, &[Held, Held, Held, HANDLE, Value, Value, Value]),
    ("ZwDuplicateToken", false, &[Held, Value, Attributes, Value, Value, HANDLE]),
    ("ZwEnumerateKey", false, &[Held, Value, Value, Out(Given(4)), Value, NUMBER]),
    ("ZwEnumerateValueKey", false, &[Held, Value, Value, Out(Given(4)), Value, NUMBER]),
    ("ZwFlushBuffersFile", true, &[Held, BLOCK]),
    ("ZwFlushBuffersFileEx", true, &[Held, Value, In(Given(3)), Value, BLOCK]),
    ("ZwFlushInstructionCache", false, &[Held, Value, Value]),
    ("ZwFlushKey", true, &[Held]),
    ("ZwFlushVirtualMemory", true, &[Held, Both(8), Both(8), BLOCK]),
    ("ZwFreeVirtualMemory", false, &[Held, Both(8), Both(8), Value]),
    ("ZwFsControlFile", true, &[Held, Held, Value, Value, BLOCK, Value, In(Given(7)), Value, Out(Given(9)), Value]),
    ("ZwGetContextThread", false, &[Held, Both(1232)]),
    ("ZwGetNextProcess", false, &[Held, Value, Value, Value, HANDLE]),
    ("ZwGetNextThread", false, &[Held, Held, Value, Value, Value, HANDLE]),
    ("ZwImpersonateAnonymousToken", false, &[Held]),
    ("ZwInitiatePowerAction", false, &[Value, Value, Value, Value]),
    ("ZwIsProcessInJob", false, &[Held, Held]),
    ("ZwLoadDriver", true, &[Text]),
    ("ZwLoadKey", false, &[Attributes, Attributes]),
    ("ZwLoadKeyEx", false, &[Attributes, Attributes, Value, Held, Held, Value, HANDLE, Value]),
    ("ZwLockFile", true, &[Held, Held, Value, Value, BLOCK, OFFSET, OFFSET, Value, Value, Value]),
    ("ZwLockVirtualMemory", false, &[Held, Both(8), Both(8), Value]),
    ("ZwMakeTemporaryObject", false, &[Held]),
    ("ZwMapViewOfSection", false, &[Held, Held, Both(8), Value, Value, Both(8), Both(8), Value, Value, Value]),
    ("ZwMapViewOfSectionEx", false, &[Held, Held, Both(8), Both(8), Both(8), Value, Value, In(Times(8, 16)), Value]),
    ("ZwNotifyChangeDirectoryFile", true, &[Held, Held, Value, Value, BLOCK, Out(Given(6)), Value, Value, Value]),
    ("ZwNotifyChangeDirectoryFileEx", true, &[Held, Held, Value, Value, BLOCK, Out(Given(6)), Value, Value, Value, Value]),
    ("ZwNotifyChangeKey", true, &[Held, Held, Value, Value, BLOCK, Value, Value, Out(Given(8)), Value, Value]),
    ("ZwNotifyChangeSession", false, &[Held, Value, In(Of(8)), Value, Value, Value, In(Given(7)), Value]),
    ("ZwOpenDirectoryObject", false, &[HANDLE, Value, Attributes]),
    ("ZwOpenEvent", false, &[HANDLE, Value, Attributes]),
    ("ZwOpenFile", true, &[HANDLE, Value, Attributes, BLOCK, Value, Value]),
    ("ZwOpenJobObject", false, &[HANDLE, Value, Attributes]),
    ("ZwOpenKey", false, &[HANDLE, Value, Attributes]),
    ("ZwOpenKeyEx", false, &[HANDLE, Value, Attributes, Value]),
    ("ZwOpenKeyTransacted", false, &[HANDLE, Value, Attributes, Held]),
    ("ZwOpenKeyTransactedEx", false, &[HANDLE, Value, Attributes, Value, Held]),
    ("ZwOpenMutant", false, &[HANDLE, Value, Attributes]),
    ("ZwOpenProcess", false, &[HANDLE, Value, Attributes, In(Of(16))]),
    ("ZwOpenProcessToken", false, &[Held, Value, HANDLE]),
    ("ZwOpenProcessTokenEx", false, &[Held, Value, Value, HANDLE]),
    ("ZwOpenRegistryTransaction", false, &[HANDLE, Value, Attributes]),
    ("ZwOpenSection", false, &[HANDLE, Value, Attributes]),
    ("ZwOpenSemaphore", false, &[HANDLE, Value, Attributes]),
    ("ZwOpenSession", false, &[HANDLE, Value, Attributes]),
    ("ZwOpenSymbolicLinkObject", false, &[HANDLE, Value, Attributes]),
    ("ZwOpenThread", false, &[HANDLE, Value, Attributes, In(Of(16))]),
    ("ZwOpenThreadToken", false, &[Held, Value, Value, HANDLE]),
    ("ZwOpenThreadTokenEx", false, &[Held, Value, Value, Value, HANDLE]),
    ("ZwOpenTimer", false, &[HANDLE, Value, Attributes]),
    ("ZwPowerInformation", false, &[Value, In(Given(2)), Value, Out(Given(4)), Value]),
    ("ZwProtectVirtualMemory", false, &[Held, Both(8), Both(8), Value, NUMBER]),
    ("ZwPulseEvent", false, &[Held, NUMBER]),
    ("ZwQueryDefaultLocale", false, &[Value, NUMBER]),
    ("ZwQueryDefaultUILanguage", false, &[Out(Of(2))]),
    ("ZwQueryDirectoryFile", true, &[Held, Held, Value, Value, BLOCK, Out(Given(6)), Value, Value, Value, Text, Value]),
    ("ZwQueryDirectoryFileEx", true, &[Held, Held, Value, Value, BLOCK, Out(Given(6)), Value, Value, Value, Text]),
    ("ZwQueryDirectoryObject", false, &[Held, Out(Given(2)), Value, Value, Value, Both(4), NUMBER]),
    ("ZwQueryEaFile", false, &[Held, BLOCK, Out(Given(3)), Value, Value, In(Given(6)), Value, Value, Value]),
    ("ZwQueryEvent", false, &[Held, Value, Out(Given(3)), Value, NUMBER]),
    ("ZwQueryFullAttributesFile", false, &[Attributes, Out(Of(56))]),
    ("ZwQueryInformationByName", false, &[Attributes, BLOCK, Out(Given(3)), Value, Value]),
    ("ZwQueryInformationFile", false, &[Held, BLOCK, Out(Given(3)), Value, Value]),
    ("ZwQueryInformationJobObject", false, &[Held, Value, Out(Given(3)), Value, NUMBER]),
    ("ZwQueryInformationProcess", false, &[Held, Value, Out(Given(3)), Value, NUMBER]),
    ("ZwQueryInformationThread", false, &[Held, Value, Out(Given(3)), Value, NUMBER]),
    ("ZwQueryInformationToken", false, &[Held, Value, Out(Given(3)), Value, NUMBER]),
    ("ZwQueryInstallUILanguage", false, &[Out(Of(2))]),
    ("ZwQueryKey", false, &[Held, Value, Out(Given(3)), Value, NUMBER]),
    ("ZwQueryLicenseValue", false, &[Text, NUMBER, Out(Given(3)), Value, NUMBER]),
    ("ZwQueryMutant", false, &[Held, Value, Out(Given(3)), Value, NUMBER]),
    ("ZwQueryObject", false, &[Held, Value, Out(Given(3)), Value, NUMBER]),
    ("ZwQuerySection", false, &[Held, Value, Out(Given(3)), Value, Out(Of(8))]),
    ("ZwQuerySecurityObject", false, &[Held, Value, Out(Given(3)), Value, NUMBER]),
    ("ZwQuerySecurityPolicy", false, &[Text, Text, Text, NUMBER, Out(Pointed(5)), Both(4)]),
    ("ZwQuerySemaphore", false, &[Held, Value, Out(Given(3)), Value, NUMBER]),
    ("ZwQuerySymbolicLinkObject", false, &[Held, TextRoom, NUMBER]),
    ("ZwQuerySystemInformation", false, &[Value, Room(Given(2)), Value, NUMBER]),
    ("ZwQuerySystemInformationEx", false, &[Value, In(Given(2)), Value, Out(Given(4)), Value, NUMBER]),
    ("ZwQuerySystemTime", false, &[Out(Of(8))]),
    ("ZwQueryTimerResolution", false, &[NUMBER, NUMBER, NUMBER]),
    ("ZwQueryValueKey", false, &[Held, Text, Value, Out(Given(4)), Value, NUMBER]),
    ("ZwQueryVirtualMemory", false, &[Held, Value, Value, Out(Given(4)), Value, Out(Of(8))]),
    ("ZwQueryVolumeInformationFile", false, &[Held, BLOCK, Out(Given(3)), Value, Value]),
    ("ZwQueryWnfStateData", false, &[In(Of(8)), In(Of(16)), Value, NUMBER, Out(Pointed(5)), Both(4)]),
    ("ZwQueryWnfStateNameInformation", false, &[In(Of(8)), Value, Value, Out(Given(4)), Value]),
    ("ZwReadFile", true, &[Held, Held, Value, Value, BLOCK, Out(Given(6)), Value, OFFSET, In(Of(4))]),
    ("ZwReadVirtualMemory", false, &[Held, Value, Out(Given(3)), Value, Out(Of(8))]),
    ("ZwReleaseMutant", false, &[Held, NUMBER]),
    ("ZwReleaseSemaphore", false, &[Held, Value, NUMBER]),
    ("ZwRemoveIoCompletion", true, &[Held, Out(Of(8)), Out(Of(8)), BLOCK, OFFSET]),
    ("ZwRemoveIoCompletionEx", true, &[Held, Out(Times(2, 32)), Value, NUMBER, OFFSET, Value]),
    ("ZwRenameKey", false, &[Held, Text]),
    ("ZwResetEvent", false, &[Held, NUMBER]),
    ("ZwResetWriteWatch", false, &[Held, Value, Value]),
    ("ZwRestoreKey", false, &[Held, Held, Value]),
    ("ZwResumeProcess", false, &[Held]),
    ("ZwResumeThread", false, &[Held, NUMBER]),
    ("ZwRollbackRegistryTransaction", false, &[Held, Value]),
    ("ZwRollbackTransaction", false, &[Held, Value]),
    ("ZwSaveKey", false, &[Held, Held]),
    ("ZwSaveKeyEx", false, &[Held, Held, Value]),
    ("ZwSetContextThread", false, &[Held, In(Of(1232))]),
    ("ZwSetEaFile", false, &[Held, BLOCK, In(Given(3)), Value]),
    ("ZwSetEvent", false, &[Held, NUMBER]),
    ("ZwSetInformationFile", false, &[Held, BLOCK, In(Given(3)), Value, Value]),
    ("ZwSetInformationJobObject", false, &[Held, Value, In(Given(3)), Value]),
    ("ZwSetInformationKey", false, &[Held, Value, In(Given(3)), Value]),
    ("ZwSetInformationObject", false, &[Held, Value, In(Given(3)), Value]),
    ("ZwSetInformationProcess", false, &[Held, Value, In(Given(3)), Value]),
    ("ZwSetInformationThread", false, &[Held, Value, In(Given(3)), Value]),
    ("ZwSetInformationToken", false, &[Held, Value, In(Given(3)), Value]),
    ("ZwSetInformationVirtualMemory", false, &[Held, Value, Value, In(Times(2, 16)), In(Given(5)), Value]),
    ("ZwSetIoCompletion", false, &[Held, Value, Value, Value, Value]),
    ("ZwSetIoCompletionEx", false, &[Held, Held, Value, Value, Value, Value]),
    ("ZwSetSecurityObject", false, &[Held, Value, Descriptor]),
    ("ZwSetSystemInformation", false, &[Value, In(Given(2)), Value]),
    ("ZwSetSystemTime", false, &[OFFSET, Out(Of(8))]),
    ("ZwSetTimer", false, &[Held, OFFSET, Value, Value, Value, Value, Out(Of(1))]),
    ("ZwSetTimerEx", false, &[Held, Value, Room(Given(3)), Value]),
    ("ZwSetTimerResolution", false, &[Value, Value, NUMBER]),
    ("ZwSetValueKey", false, &[Held, Text, Value, Value, In(Given(5)), Value]),
    ("ZwSetVolumeInformationFile", false, &[Held, BLOCK, In(Given(3)), Value, Value]),
    ("ZwSuspendProcess", false, &[Held]),
    ("ZwSuspendThread", false, &[Held, NUMBER]),
    ("ZwSystemDebugControl", false, &[Value, In(Given(2)), Value, Out(Given(4)), Value, NUMBER]),
    ("ZwTerminateJobObject", false, &[Held, Value]),
    ("ZwTerminateProcess", false, &[Held, Value]),
    ("ZwTerminateThread", false, &[Held, Value]),
    ("ZwTraceControl", false, &[Value, In(Given(2)), Value, Out(Given(4)), Value, NUMBER]),
    ("ZwTraceEvent", false, &[Value, Value, In(Given(2)), Value]),
    ("ZwUnloadDriver", true, &[Text]),
    ("ZwUnloadKey", false, &[Attributes]),
    ("ZwUnloadKey2", false, &[Attributes, Value]),
    ("ZwUnloadKeyEx", false, &[Attributes, Held]),
    ("ZwUnlockFile", true, &[Held, BLOCK, OFFSET, OFFSET, Value]),
    ("ZwUnlockVirtualMemory", false, &[Held, Both(8), Both(8), Value]),
    ("ZwUnmapViewOfSection", false, &[Held, Value]),
    ("ZwUpdateWnfStateData", false, &[In(Of(8)), In(Given(2)), Value, In(Of(16)), Value, Value, Value]),
    ("ZwWaitForMultipleObjects", true, &[Value, Handles(0), Value, Value, OFFSET]),
    ("ZwWaitForSingleObject", true, &[Held, Value, OFFSET]),
    ("ZwWriteFile", true, &[Held, Held, Value, Value, BLOCK, In(Given(6)), Value, OFFSET, In(Of(4))]),
    ("ZwWriteVirtualMemory", false, &[Held, Value, In(Given(3)), Value, Out(Of(8))]),
];

struct Known {
    entry: Entry,
    waits: bool,
    kinds: &'static [Kind],
}

fn known(index: usize) -> Option<&'static Known> {
    static KNOWN: OnceLock<Vec<Option<Known>>> = OnceLock::new();
    let known = KNOWN.get_or_init(|| {
        let find = |name: &&str| {
            let signature = SIGNATURES.iter().find(|(known, ..)| known == name);
            let &(_, waits, kinds) = signature?;
            let service = format!("Nt{}", name.strip_prefix("Zw")?);
            let entry = self::service(service.as_str())?;
            Some(Known {
                entry,
                waits,
                kinds,
            })
        };
        SYSTEM_CALLS.iter().map(find).collect()
    });
    known.get(index)?.as_ref()
}

struct Return {
    to: u64,
    block: usize,
    len: usize,
}

struct Copied<'a> {
    machine: &'a Machine,
    client: Client<'a>,
    blocks: Vec<Box<[u64]>>,
    returns: Vec<Return>,
    made: Vec<(u64, usize)>,
    borrowed: Vec<Handle>,
    is_for_kernel: bool,
}

#[derive(Clone, Copy)]
struct Client<'a> {
    process: Option<&'a Arc<Process>>,
    thread: u64,
}

fn word(bytes: &[u8], at: usize) -> u64 {
    let found = bytes.get(at..).and_then(<[u8]>::first_chunk);
    found.map_or(0, |bytes| u64::from_le_bytes(*bytes))
}

fn is_of_program(address: u64) -> bool {
    address <= rikka_nt_abi::memory::HIGHEST_USER_ADDRESS as u64
}

fn moved(block: &[u64], from: u64, to: u64) -> Vec<u8> {
    let range = from..=from + size_of_val(block) as u64;
    let lead = |word: u64| {
        if range.contains(&word) {
            word - from + to
        } else {
            word
        }
    };
    let words = block.iter().map(|word| lead(*word));
    words.flat_map(u64::to_le_bytes).collect()
}

impl Copied<'_> {
    fn room(&mut self, len: usize) -> Result<u64, NtStatus> {
        if len > MOST_LEN {
            return Err(INVALID_PARAMETER);
        }
        let block = vec![0; len.div_ceil(WORD).max(1)].into_boxed_slice();
        let address = block.as_ptr() as u64;
        self.blocks.push(block);
        Ok(address)
    }

    fn read(&self, from: u64, len: usize) -> Result<Vec<u8>, NtStatus> {
        if is_of_program(from) {
            let process = self.client.process.ok_or(NtStatus::ACCESS_VIOLATION)?;
            let mut bytes = vec![0; len];
            return process.read_memory(from, &mut bytes).map(|()| bytes);
        }
        let bytes = self.machine.read(from, len);
        bytes.map_err(|_| NtStatus::ACCESS_VIOLATION)
    }

    fn write(&self, to: u64, bytes: &[u8]) -> Result<(), NtStatus> {
        if is_of_program(to) {
            let process = self.client.process.ok_or(NtStatus::ACCESS_VIOLATION)?;
            return process.write_memory(to, bytes);
        }
        let written = self.machine.write(to, bytes);
        written.map_err(|_| NtStatus::ACCESS_VIOLATION)
    }

    fn bring(&mut self, from: u64, len: usize) -> Result<u64, NtStatus> {
        if from == 0 {
            return Ok(0);
        }
        let to = self.room(len)?;
        let bytes = self.read(from, len)?;
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), to as *mut u8, len) };
        Ok(to)
    }

    fn question(&mut self, from: u64, code: u32, len: usize) -> Result<u64, NtStatus> {
        const SOCKET_OPTION: u32 = 0x1_20bf;
        const VALUE_AT: usize = 2;
        const WORDS: usize = 4;
        let to = self.bring(from, len)?;
        if code == SOCKET_OPTION && to != 0 && len >= WORDS * WORD {
            let words = to as *mut [u64; WORDS];
            let [.., value, value_len] = unsafe { words.read() };
            let value = self.bring(value, value_len as usize)?;
            unsafe { (*words)[VALUE_AT] = value };
        }
        Ok(to)
    }

    fn give(&mut self, to: u64, len: usize) -> Result<u64, NtStatus> {
        if to == 0 {
            return Ok(0);
        }
        let place = self.room(len)?;
        let block = self.blocks.len() - 1;
        self.returns.push(Return { to, block, len });
        Ok(place)
    }

    fn exchange(&mut self, at: u64, len: usize) -> Result<u64, NtStatus> {
        let place = self.bring(at, len)?;
        if place != 0 {
            let block = self.blocks.len() - 1;
            self.returns.push(Return { to: at, block, len });
        }
        Ok(place)
    }

    fn sid(&mut self, from: u64) -> Result<u64, NtStatus> {
        const HEAD_LEN: usize = 8;
        const COUNT_AT: usize = 1;
        if from == 0 {
            return Ok(0);
        }
        let head = self.read(from, HEAD_LEN)?;
        self.bring(from, HEAD_LEN + usize::from(head[COUNT_AT]) * 4)
    }

    fn message_len(&self, at: u64) -> Result<usize, NtStatus> {
        const HEAD_LEN: usize = 40;
        if at == 0 {
            return Ok(0);
        }
        let lens = self.read(at, 4)?;
        Ok(usize::from(u16::from_le_bytes([lens[2], lens[3]])).max(HEAD_LEN))
    }

    fn message_room(&mut self, at: u64, room: u64) -> Result<u64, NtStatus> {
        if at == 0 {
            return Ok(0);
        }
        let begun = self.message_len(at)?;
        let len = match room {
            0 => begun,
            room => word(&self.read(room, WORD)?, 0) as usize,
        };
        let begun = self.read(at, begun.min(len))?;
        let place = self.give(at, len)?;
        unsafe { std::ptr::copy_nonoverlapping(begun.as_ptr(), place as *mut u8, begun.len()) };
        Ok(place)
    }

    fn extras(&mut self, at: u64) -> Result<u64, NtStatus> {
        const HEAD_LEN: usize = 8;
        const VIEW: u32 = 1 << 30;
        const LENS: [(u32, usize); 6] = [
            (1 << 31, 24),
            (VIEW, 32),
            (1 << 29, 32),
            (1 << 28, 24),
            (1 << 27, 24),
            (1 << 25, 8),
        ];
        if at == 0 {
            return Ok(0);
        }
        let head = word(&self.read(at, HEAD_LEN)?, 0);
        let (allocated, valid) = (head as u32, (head >> 32) as u32);
        if valid & VIEW != 0 {
            return Err(NtStatus::NOT_SUPPORTED);
        }
        let wanted = LENS.iter().filter(|(flag, _)| allocated & flag != 0);
        self.exchange(at, HEAD_LEN + wanted.map(|(_, len)| len).sum::<usize>())
    }

    fn text(&mut self, from: u64) -> Result<u64, NtStatus> {
        const TEXT_LEN: usize = 16;
        let to = self.bring(from, TEXT_LEN)?;
        if to != 0 {
            let place = to as *mut [u64; 2];
            let [lens, letters] = unsafe { place.read() };
            let letters = self.bring(letters, usize::from(lens as u16))?;
            unsafe { place.write([lens, letters]) };
        }
        Ok(to)
    }

    fn text_room(&mut self, from: u64) -> Result<u64, NtStatus> {
        const TEXT_LEN: usize = 16;
        const LEN_LEN: usize = 2;
        let to = self.bring(from, TEXT_LEN)?;
        if to != 0 {
            let block = self.blocks.len() - 1;
            self.returns.push(Return {
                to: from,
                block,
                len: LEN_LEN,
            });
            let place = to as *mut [u64; 2];
            let [lens, letters] = unsafe { place.read() };
            let room = self.give(letters, usize::from((lens >> 16) as u16))?;
            unsafe { place.write([lens, room]) };
        }
        Ok(to)
    }

    fn descriptor(&mut self, from: u64) -> Result<u64, NtStatus> {
        const HEAD_LEN: usize = 40;
        const IS_RELATIVE: u64 = 0x8000;
        const SID_HEAD: usize = 8;
        if from == 0 {
            return Ok(0);
        }
        let head = self.read(from, 20)?;
        let control = word(&head, 0) >> 16;
        let to = self.room(HEAD_LEN)?;
        let place = to as *mut [u64; HEAD_LEN / WORD];
        let mut words = [0; HEAD_LEN / WORD];
        let is_relative = control & IS_RELATIVE != 0;
        let whole = if is_relative {
            head.clone()
        } else {
            self.read(from, HEAD_LEN)?
        };
        for index in 0..4 {
            let part = if is_relative {
                match word(&whole, 4 + index * 4) as u32 {
                    0 => 0,
                    offset => from + u64::from(offset),
                }
            } else {
                word(&whole, 8 + index * 8)
            };
            if part == 0 {
                continue;
            }
            let start = self.read(part, SID_HEAD)?;
            let is_sid = index < 2;
            let len = if is_sid {
                SID_HEAD + usize::from(start[1]) * 4
            } else {
                usize::from(u16::from_le_bytes([start[2], start[3]]))
            };
            words[1 + index] = self.bring(part, len)?;
        }
        words[0] = u64::from(head[0]) | (control & !IS_RELATIVE & 0xffff) << 16;
        unsafe { place.write(words) };
        Ok(to)
    }

    fn attributes(&mut self, from: u64) -> Result<u64, NtStatus> {
        const ATTRIBUTES_LEN: usize = 48;
        const ROOT: usize = 1;
        const NAME: usize = 2;
        const FLAGS: usize = 3;
        const DESCRIPTOR: usize = 4;
        const QUALITY: usize = 5;
        const QUALITY_LEN: usize = 12;
        const IS_KERNEL_HANDLE: u64 = 0x200;
        const FORCES_ACCESS_CHECK: u64 = 0x400;
        let to = self.bring(from, ATTRIBUTES_LEN)?;
        if to != 0 {
            let place = to as *mut [u64; ATTRIBUTES_LEN / WORD];
            let mut words = unsafe { place.read() };
            self.is_for_kernel = words[FLAGS] & IS_KERNEL_HANDLE != 0;
            words[ROOT] = self.handle(words[ROOT])?;
            words[NAME] = self.text(words[NAME])?;
            words[FLAGS] &= !(IS_KERNEL_HANDLE | FORCES_ACCESS_CHECK);
            words[DESCRIPTOR] = self.descriptor(words[DESCRIPTOR])?;
            words[QUALITY] = self.bring(words[QUALITY], QUALITY_LEN)?;
            unsafe { place.write(words) };
        }
        Ok(to)
    }

    fn lend(&mut self, object: Arc<Object>, access: u32) -> u64 {
        let handle = Process::current().handles.insert(object, access, false);
        self.borrowed.push(handle);
        handle.0
    }

    fn handle(&mut self, given: u64) -> Result<u64, NtStatus> {
        const ALL_ACCESS: u32 = 0x001f_ffff;
        let handle = objects::system_handle(given);
        let Some(process) = self.client.process.cloned() else {
            return Ok(handle.0);
        };
        if given == 0 || handle.0 != given {
            return Ok(handle.0);
        }
        let _shared = Private::leave();
        if handle == Handle::CURRENT_PROCESS {
            return Ok(self.lend(Arc::new(Object::Process(process)), ALL_ACCESS));
        }
        if handle == Handle::CURRENT_THREAD {
            let thread = Session::current().thread(self.client.thread as u32);
            let thread = thread.ok_or(NtStatus::INVALID_HANDLE)?;
            return Ok(self.lend(Arc::new(Object::Thread(thread)), ALL_ACCESS));
        }
        let object = process.handles.get(handle)?;
        let (access, _) = process.handles.grant(handle)?;
        Ok(self.lend(object, access))
    }

    fn handles(&mut self, from: u64, count: usize) -> Result<u64, NtStatus> {
        const MOST: usize = 64;
        if count > MOST {
            return Err(INVALID_PARAMETER);
        }
        let to = self.bring(from, count * WORD)?;
        for index in 0..count {
            let place = unsafe { (to as *mut u64).add(index) };
            let handle = self.handle(unsafe { place.read() })?;
            unsafe { place.write(handle) };
        }
        Ok(to)
    }

    fn hand_out(&self, handle: u64) -> Result<u64, NtStatus> {
        let Some(process) = self.client.process.filter(|_| !self.is_for_kernel) else {
            return Ok(SYSTEM_HANDLES + handle);
        };
        let _shared = Private::leave();
        let own = &Process::current().handles;
        let object = own.get(Handle(handle))?;
        let (access, is_inherited) = own.grant(Handle(handle))?;
        let handed = process.handles.insert(object, access, is_inherited);
        own.close(Handle(handle))?;
        Ok(handed.0)
    }

    fn give_back(&self) -> Result<(), NtStatus> {
        for &Return { to, block, len } in &self.returns {
            let block = &self.blocks[block];
            let bytes = moved(block, block.as_ptr() as u64, to);
            self.write(to, &bytes[..len])?;
        }
        for &(to, block) in &self.made {
            let handle = unsafe { self.blocks[block].as_ptr().read_volatile() };
            if handle != 0 {
                let handle = self.hand_out(handle)?;
                self.write(to, &handle.to_le_bytes())?;
            }
        }
        Ok(())
    }
}

impl Drop for Copied<'_> {
    fn drop(&mut self) {
        let _shared = Private::leave();
        for handle in self.borrowed.drain(..) {
            let _ = Process::current().handles.close(handle);
        }
    }
}

const EVENT: usize = 1;
const IO_BLOCK: usize = 4;

fn is_transfer(kinds: &[Kind]) -> bool {
    let is_event = |kind: Option<&Kind>| matches!(kind, Some(Held));
    is_event(kinds.first())
        && is_event(kinds.get(EVENT))
        && matches!(kinds.get(IO_BLOCK), Some(Out(Of(16))))
}

fn perform(
    machine: &Machine,
    known: &Known,
    given: &[u64],
    client: Client<'_>,
) -> Result<NtStatus, NtStatus> {
    let mut copied = Copied {
        machine,
        client,
        blocks: Vec::new(),
        returns: Vec::new(),
        made: Vec::new(),
        borrowed: Vec::new(),
        is_for_kernel: false,
    };
    let len_of = |copied: &Copied<'_>, value: u64, len: Len| match len {
        Times(index, size) => Ok(given[index] as u32 as usize * size),
        Counted(..) if value == 0 => Ok(0),
        Counted(head, size) => {
            let count = copied.read(value, 4)?;
            let count = count
                .first_chunk()
                .map_or(0, |count| u32::from_le_bytes(*count));
            Ok(head + count as usize * size)
        }
        Of(len) => Ok(len),
        Given(index) => Ok(given[index] as u32 as usize),
        Pointed(index) if given[index] == 0 => Ok(0),
        Pointed(index) => {
            let len = copied.read(given[index], 4)?;
            Ok(len.first_chunk().map_or(0, |len| u32::from_le_bytes(*len)) as usize)
        }
    };
    let mut arguments = [0; MOST_ARGUMENTS];
    for (index, kind) in known.kinds.iter().enumerate() {
        let value = given[index];
        arguments[index] = match *kind {
            Value => value,
            Held => copied.handle(value)?,
            Handles(count) => copied.handles(value, given[count] as usize)?,
            Made if value == 0 => 0,
            Made => {
                let place = copied.room(WORD)?;
                copied.made.push((value, copied.blocks.len() - 1));
                place
            }
            Question => copied.question(value, given[5] as u32, given[7] as u32 as usize)?,
            In(len) => copied.bring(value, len_of(&copied, value, len)?)?,
            Text => copied.text(value)?,
            TextRoom => copied.text_room(value)?,
            Attributes => copied.attributes(value)?,
            Descriptor => copied.descriptor(value)?,
            Both(len) => copied.exchange(value, len)?,
            Room(len) => copied.exchange(value, len_of(&copied, value, len)?)?,
            Sid => copied.sid(value)?,
            Message => {
                let len = copied.message_len(value)?;
                copied.bring(value, len)?
            }
            MessageRoom(room) => copied.message_room(value, given[room])?,
            Extras => copied.extras(value)?,
            Out(len) => copied.give(value, len_of(&copied, value, len)?)?,
        };
    }
    let is_transfer = is_transfer(known.kinds);
    if is_transfer {
        arguments[2] = 0;
        arguments[3] = 0;
        if arguments[EVENT] == 0 {
            const ALL_ACCESS: u32 = 0x001f_0003;
            let _shared = Private::leave();
            let event = Arc::new(Object::Event(Event::new(true, false)));
            arguments[EVENT] = copied.lend(event, ALL_ACCESS);
        }
    }
    let mut status = call_entry(known.entry, &arguments);
    if is_transfer && status == NtStatus::PENDING {
        let wait = service("NtWaitForSingleObject").ok_or(NtStatus::NOT_IMPLEMENTED)?;
        call_entry(wait, &[arguments[EVENT], 0, 0]);
        let block = arguments[IO_BLOCK] as *const u32;
        if !block.is_null() {
            status = NtStatus(unsafe { block.read_volatile() });
        }
    }
    copied.give_back()?;
    Ok(status)
}

fn call_entry(Entry(entry): Entry, arguments: &[u64]) -> NtStatus {
    let mut frame = Frame::with_arguments(arguments);
    let _shared = Private::leave();
    NtStatus(unsafe { entry(&mut frame) } as u32)
}

fn service(name: &str) -> Option<Entry> {
    static ENTRIES: OnceLock<HashMap<&'static str, Entry>> = OnceLock::new();
    ENTRIES
        .get_or_init(services::implemented)
        .get(name)
        .copied()
}

thread_local! {
    static CALLING: Cell<Option<ClientId>> = const { Cell::new(None) };
}

pub(crate) fn calling_client() -> Option<ClientId> {
    CALLING.get()
}

pub(super) fn forget_client() {
    CALLING.set(None);
}

pub(crate) fn acting_thread_id() -> u32 {
    match current_thread_id() {
        0 => calling_client().map_or(0, |client| client.thread as u32),
        id => id,
    }
}

fn run(machine: &Machine, known: &Known, given: &[u64], client: Client<'_>) -> NtStatus {
    CALLING.set(Some(ClientId {
        process: client.process.map_or(SYSTEM, |process| process.id().into()),
        thread: client.thread,
    }));
    perform(machine, known, given, client).unwrap_or_else(|status| status)
}

const SYSTEM: u64 = 4;

fn client_of(process: u64) -> Option<Arc<Process>> {
    let _shared = Private::leave();
    let process = (process != SYSTEM).then(|| pages::process_of(process).ok())?;
    process.filter(|process| !process.is_current())
}

pub(super) enum Answer {
    Now(NtStatus),
    Later,
}

pub(super) fn call(machine: &Machine, [index, given, token, process, thread]: [u64; 5]) -> Answer {
    let _private = Private::enter();
    let Some(known) = known(index as usize) else {
        let name = SYSTEM_CALLS.get(index as usize).unwrap_or(&"?");
        tracing::warn!(name, "driver called what is not there");
        return Answer::Now(NtStatus::NOT_IMPLEMENTED);
    };
    let bytes = match machine.read(given, MOST_ARGUMENTS * WORD) {
        Ok(bytes) => bytes,
        Err(error) => return Answer::Now(failed(error)),
    };
    let arguments: Vec<u64> = (0..MOST_ARGUMENTS)
        .map(|index| word(&bytes, index * WORD))
        .collect();
    if !known.waits {
        let process = client_of(process);
        let client = Client {
            process: process.as_ref(),
            thread,
        };
        return Answer::Now(run(machine, known, &arguments, client));
    }
    let Ok(machine) = host::machine() else {
        return Answer::Now(NtStatus::UNSUCCESSFUL);
    };
    let work = move || {
        let process = client_of(process);
        let client = Client {
            process: process.as_ref(),
            thread,
        };
        let status = run(&machine, known, &arguments, client);
        drop(process);
        let told = machine.post(OrderKind::Finish, [token, 0, status.0.into()]);
        if let Err(error) = told {
            failed(error);
        }
    };
    match host::run_aside(work) {
        Ok(()) => Answer::Later,
        Err(_) => Answer::Now(NtStatus::NO_MEMORY),
    }
}

pub(super) fn wait(machine: &Machine, [handles, count, manner]: [u64; 3]) -> Result<u64, NtStatus> {
    let (for_all, thread) = (manner as u32, manner >> 32);
    CALLING.set(Some(ClientId {
        process: SYSTEM,
        thread,
    }));
    const ANY: u64 = 1;
    const FAILURE: u32 = 0x8000_0000;
    let len = (count as usize + 1) * WORD;
    let bytes = machine.read(handles, len).map_err(failed)?;
    let handle = |index: u64| objects::system_handle(word(&bytes, index as usize * WORD)).0;
    let wait = service("NtWaitForMultipleObjects").ok_or(NtStatus::NOT_IMPLEMENTED)?;
    let wait = |handles: &[u64], kind: u64| {
        let given = [handles.len() as u64, handles.as_ptr() as u64, kind, 0, 0];
        match call_entry(wait, &given) {
            NtStatus(status) if status & FAILURE != 0 => Err(NtStatus(status)),
            NtStatus(status) => Ok(status.into()),
        }
    };
    let wanted: Vec<u64> = (0..count).map(handle).collect();
    let stop = handle(count);
    if for_all == 0 {
        let all: Vec<u64> = wanted.iter().copied().chain([stop]).collect();
        return wait(&all, ANY);
    }
    for &one in &wanted {
        if wait(&[one, stop], ANY)? == 1 {
            return Ok(count);
        }
    }
    Ok(0)
}
