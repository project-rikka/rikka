use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicPtr, Ordering};

use rikka_nt_abi::NtStatus;
use rikka_nt_image::FlatImage;
use rikka_nt_shared::RwLock;

use super::arguments::Service;
use super::{
    access, atom, completion, debug, directory, file, job, license, lpc, memory, nls, notification,
    object, partition, port, power, process, registry, ring, section, session, signing, sync,
    system, thread, timer, token, trace,
};
use crate::cpu::{Entry, Frame, RawEntry, SERVICE_COUNT, register};

use crate::process::Process;
use crate::session::Session;
use crate::thread::{current_thread_id, is_known_to_subsystem};

const TRACE_TARGET: &str = "rikka_nt::calls";
const TRACED_ARGUMENTS: usize = 6;

struct Named {
    name: String,
    entry: Option<Entry>,
    returns_status: bool,
    address: u32,
}

pub(crate) struct Stub {
    pub(crate) address: u32,
    pub(crate) is_of_subsystem: bool,
}

pub(crate) fn stub_of(number: u32) -> Option<Stub> {
    let named = *NAMES.read().get(&number)?;
    Some(Stub {
        address: named.address,
        is_of_subsystem: !named.returns_status,
    })
}

static NAMES: RwLock<BTreeMap<u32, &'static Named>> = RwLock::new(BTreeMap::new());

macro_rules! table {
    ($($name:ident => $service:path,)*) => {
        pub(crate) fn implemented() -> HashMap<&'static str, Entry> {
            HashMap::from([$((stringify!($name), $service.entry()),)*])
        }
    };
}

table! {
    NtAcceptConnectPort => lpc::accept,
    NtAccessCheck => access::check,
    NtAccessCheckAndAuditAlarm => access::check_and_audit,
    NtAccessCheckByType => access::check_by_type,
    NtAccessCheckByTypeAndAuditAlarm => access::check_by_type_and_audit,
    NtAccessCheckByTypeResultList => access::check_by_type_list,
    NtAccessCheckByTypeResultListAndAuditAlarm => access::check_by_type_list_and_audit,
    NtAddAtom => atom::add_plain,
    NtAddAtomEx => atom::add,
    NtAdjustGroupsToken => token::adjust_groups,
    NtAdjustPrivilegesToken => token::adjust_privileges,
    NtAlertMultipleThreadByThreadId => thread::alert_several,
    NtAlertResumeThread => thread::alert_and_resume,
    NtAlertThread => thread::alert_wait,
    NtAlertThreadByThreadId => thread::alert_by_id,
    NtAlertThreadByThreadIdEx => thread::alert_by_id_extended,
    NtAllocateLocallyUniqueId => system::allocate_unique_id,
    NtAllocateReserveObject => completion::create_reserve,
    NtAllocateUuids => system::allocate_uuids,
    NtAllocateVirtualMemory => memory::allocate,
    NtAllocateVirtualMemoryEx => memory::allocate_extended,
    NtAlpcAcceptConnectPort => port::accept_connection,
    NtAlpcCancelMessage => port::cancel_message,
    NtAlpcConnectPort => port::connect_port,
    NtAlpcConnectPortEx => port::connect_port_extended,
    NtAlpcCreatePort => port::create_port,
    NtAlpcCreatePortSection => port::create_port_section,
    NtAlpcCreateResourceReserve => port::create_reserve,
    NtAlpcCreateSectionView => port::create_section_view,
    NtAlpcCreateSecurityContext => port::create_security_context,
    NtAlpcDeletePortSection => port::delete_port_section,
    NtAlpcDeleteResourceReserve => port::delete_reserve,
    NtAlpcDeleteSectionView => port::delete_section_view,
    NtAlpcDeleteSecurityContext => port::delete_security_context,
    NtAlpcDisconnectPort => port::disconnect,
    NtAlpcImpersonateClientOfPort => port::impersonate,
    NtAlpcOpenSenderProcess => port::open_sender_process,
    NtAlpcOpenSenderThread => port::open_sender_thread,
    NtAlpcQueryInformation => port::query,
    NtAlpcQueryInformationMessage => port::query_message,
    NtAlpcRevokeSecurityContext => port::delete_security_context,
    NtAlpcSendWaitReceivePort => port::send_wait_receive,
    NtAlpcSetInformation => port::set,
    NtApphelpCacheControl => system::compatibility::control,
    NtAreMappedFilesTheSame => memory::are_mapped_files_same,
    NtAssignProcessToJobObject => job::assign,
    NtAssociateWaitCompletionPacket => completion::associate_wait_packet,
    NtCallbackReturn => process::return_from_callback,
    NtCancelIoFile => file::cancel,
    NtCancelIoFileEx => file::cancel_extended,
    NtCancelSynchronousIoFile => file::cancel_of_thread,
    NtCancelTimer => timer::cancel,
    NtCancelTimer2 => timer::cancel_high_resolution,
    NtCancelWaitCompletionPacket => completion::cancel_wait_packet,
    NtChangeProcessState => process::change_state,
    NtChangeThreadState => thread::change_state,
    NtClearEvent => sync::clear_event,
    NtClose => sync::close,
    NtCloseObjectAuditAlarm => access::audit,
    NtCommitRegistryTransaction => registry::commit_transaction,
    NtCommitTransaction => registry::commit_transaction,
    NtCompactKeys => registry::compact_keys,
    NtCompareObjects => object::compare,
    NtCompareTokens => token::compare,
    NtCompleteConnectPort => lpc::complete_connection,
    NtCompressKey => registry::compress_key,
    NtConnectPort => lpc::connect,
    NtContinue => process::resume_context,
    NtContinueEx => process::resume_context_extended,
    NtCopyFileChunk => file::copy_chunk,
    NtCreateDebugObject => debug::create,
    NtCreateDirectoryObject => directory::create_directory,
    NtCreateDirectoryObjectEx => directory::create_directory_extended,
    NtCreateEvent => sync::create_event,
    NtCreateFile => file::create_file,
    NtCreateIRTimer => timer::create_resilient,
    NtCreateIoCompletion => completion::create_port,
    NtCreateIoRing => ring::create,
    NtCreateJobObject => job::create_job,
    NtCreateJobSet => job::create_set,
    NtCreateKey => registry::create_key,
    NtCreateKeyTransacted => registry::create_key_transacted,
    NtCreateKeyedEvent => sync::create_keyed_event,
    NtCreateLowBoxToken => token::create_contained,
    NtCreateMailslotFile => file::create_mailslot,
    NtCreateMutant => sync::create_mutant,
    NtCreateNamedPipeFile => file::create_pipe,
    NtCreatePort => lpc::create_port,
    NtCreatePrivateNamespace => directory::create_private,
    NtCreateProcessStateChange => process::create_holding,
    NtCreateRegistryTransaction => registry::create_transaction,
    NtCreateSection => section::create_section,
    NtCreateSectionEx => section::create_section_extended,
    NtCreateSemaphore => sync::create_semaphore,
    NtCreateSymbolicLinkObject => directory::create_symbolic_link,
    NtCreateThreadEx => thread::create,
    NtCreateThreadStateChange => thread::create_holding,
    NtCreateTimer => timer::create_timer,
    NtCreateTimer2 => timer::create_high_resolution,
    NtCreateToken => token::create,
    NtCreateTokenEx => token::create_extended,
    NtCreateTransaction => registry::create_transaction,
    NtCreateUserProcess => process::create,
    NtCreateWaitCompletionPacket => completion::create_wait_packet,
    NtCreateWaitablePort => lpc::create_waitable_port,
    NtCreateWnfStateName => notification::create_name,
    NtCreateWorkerFactory => completion::create_factory,
    NtDebugActiveProcess => debug::attach,
    NtDebugContinue => debug::proceed,
    NtDelayExecution => thread::delay,
    NtDeleteAtom => atom::delete,
    NtDeleteFile => file::delete,
    NtDeleteKey => registry::delete_key,
    NtDeleteObjectAuditAlarm => access::audit,
    NtDeletePrivateNamespace => directory::delete_private,
    NtDeleteValueKey => registry::delete_value,
    NtDeleteWnfStateData => notification::delete_state,
    NtDeleteWnfStateName => notification::delete_name,
    NtDeviceIoControlFile => file::control,
    NtDisplayString => system::display_string,
    NtDrawText => system::display_string,
    NtDuplicateObject => object::duplicate,
    NtDuplicateToken => token::duplicate,
    NtEnumerateKey => registry::enumerate_key,
    NtEnumerateValueKey => registry::enumerate_value,
    NtExtendSection => section::extend_section,
    NtFilterToken => token::filter,
    NtFilterTokenEx => token::filter_extended,
    NtFindAtom => atom::find,
    NtFlushBuffersFile => file::flush,
    NtFlushBuffersFileEx => file::flush_extended,
    NtFlushInstructionCache => memory::flush_instructions,
    NtFlushKey => registry::flush_key,
    NtImpersonateClientOfPort => lpc::impersonate,
    NtListenPort => lpc::listen,
    NtManagePartition => partition::manage,
    NtOpenPartition => partition::open_partition,
    NtQueryInformationPort => lpc::query,
    NtReadRequestData => lpc::read_request_data,
    NtReplyPort => lpc::reply,
    NtReplyWaitReceivePort => lpc::reply_and_receive,
    NtReplyWaitReceivePortEx => lpc::reply_and_receive_until,
    NtReplyWaitReplyPort => lpc::reply_and_wait,
    NtRequestPort => lpc::request,
    NtRequestWaitReplyPort => lpc::request_and_wait,
    NtSaveKey => registry::save_key,
    NtSaveKeyEx => registry::save_key_extended,
    NtRestoreKey => registry::restore_key,
    NtFlushProcessWriteBuffers => memory::flush_all_writes,
    NtFlushVirtualMemory => memory::flush,
    NtFlushWriteBuffer => memory::flush_writes,
    NtFreeVirtualMemory => memory::free,
    NtFsControlFile => file::control,
    NtGetCachedSigningLevel => signing::get_level,
    NtGetCompleteWnfStateSubscription => notification::next_delivery,
    NtGetContextThread => thread::get_context,
    NtGetCurrentProcessorNumber => thread::processor_number,
    NtGetCurrentProcessorNumberEx => thread::processor_number_extended,
    NtGetDevicePowerState => power::device_state,
    NtGetMUIRegistryInfo => nls::interface_registry,
    NtGetNextProcess => process::next,
    NtGetNextThread => process::next_thread,
    NtGetNlsSectionPtr => nls::section,
    NtGetWriteWatch => memory::written_pages,
    NtImpersonateAnonymousToken => token::impersonate_anonymous,
    NtImpersonateThread => thread::impersonate_thread,
    NtInitializeNlsFiles => nls::initialize,
    NtInitializeRegistry => registry::initialize,
    NtInitiatePowerAction => power::refuse_power_change,
    NtIsProcessInJob => job::is_in_job,
    NtIsSystemResumeAutomatic => power::is_resumed_by_itself,
    NtIsUILanguageComitted => nls::is_language_committed,
    NtLoadDriver => system::load_driver,
    NtLoadKey => registry::load_key,
    NtLoadKey2 => registry::load_key_with_flags,
    NtLoadKey3 => registry::load_key_with_parameters,
    NtLoadKeyEx => registry::load_key_extended,
    NtLockFile => file::lock,
    NtLockRegistryKey => registry::lock_key,
    NtLockVirtualMemory => memory::lock,
    NtMakePermanentObject => directory::make_permanent,
    NtMakeTemporaryObject => directory::make_temporary,
    NtManageHotPatch => system::manage_hot_patch,
    NtMapViewOfSection => section::map_view,
    NtMapViewOfSectionEx => section::map_view_extended,
    NtNotifyChangeDirectoryFile => file::watch_folder,
    NtNotifyChangeDirectoryFileEx => file::watch_folder_extended,
    NtNotifyChangeKey => registry::watch,
    NtNotifyChangeMultipleKeys => registry::watch_several,
    NtNotifyChangeSession => session::tell_change,
    NtOpenDirectoryObject => directory::open_directory,
    NtOpenEvent => sync::open_event,
    NtOpenFile => file::open_file,
    NtOpenIoCompletion => completion::open_port,
    NtOpenJobObject => job::open_job,
    NtOpenKey => registry::open_key,
    NtOpenKeyEx => registry::open_key_extended,
    NtOpenKeyTransacted => registry::open_key_transacted,
    NtOpenKeyTransactedEx => registry::open_key_transacted_extended,
    NtOpenKeyedEvent => sync::open_keyed_event,
    NtOpenMutant => sync::open_mutant,
    NtOpenObjectAuditAlarm => access::audit,
    NtOpenPrivateNamespace => directory::open_private,
    NtOpenProcess => process::open,
    NtOpenProcessToken => token::open_process,
    NtOpenProcessTokenEx => token::open_process_extended,
    NtOpenRegistryTransaction => registry::open_transaction,
    NtOpenSection => section::open_section,
    NtOpenSemaphore => sync::open_semaphore,
    NtOpenSession => session::open_session,
    NtOpenSymbolicLinkObject => directory::open_symbolic_link,
    NtOpenThread => thread::open,
    NtOpenThreadToken => token::open_thread,
    NtOpenThreadTokenEx => token::open_thread_extended,
    NtOpenTimer => timer::open_timer,
    NtPowerInformation => power::query,
    NtPrivilegeCheck => token::check_privileges,
    NtPrivilegeObjectAuditAlarm => access::audit,
    NtPrivilegedServiceAuditAlarm => access::audit,
    NtProtectVirtualMemory => memory::protect,
    NtPulseEvent => sync::pulse_event,
    NtQueryAttributesFile => file::query_attributes,
    NtQueryDebugFilterState => system::query_debug_filter,
    NtQueryDefaultLocale => nls::default_locale,
    NtQueryDefaultUILanguage => nls::default_language,
    NtQueryDirectoryFile => file::query_directory,
    NtQueryDirectoryFileEx => file::query_directory_extended,
    NtQueryDirectoryObject => directory::query_directory,
    NtQueryEaFile => file::query_extended_attributes,
    NtQueryEvent => sync::query_event,
    NtQueryFullAttributesFile => file::query_full_attributes,
    NtQueryInformationAtom => atom::query,
    NtQueryInformationByName => file::query_by_name,
    NtQueryInformationFile => file::query_information,
    NtQueryInformationJobObject => job::query,
    NtQueryInformationProcess => process::query,
    NtQueryInformationThread => thread::query,
    NtQueryInformationToken => token::query,
    NtQueryInstallUILanguage => nls::default_language,
    NtQueryIoCompletion => completion::query_port,
    NtQueryIoRingCapabilities => ring::capabilities,
    NtQueryKey => registry::query_key,
    NtQueryLicenseValue => license::query,
    NtQueryMultipleValueKey => registry::query_several_values,
    NtQueryMutant => sync::query_mutant,
    NtQueryObject => object::query,
    NtQueryOpenSubKeys => registry::count_open_keys,
    NtQueryPerformanceCounter => system::query_performance_counter,
    NtQuerySection => section::query_section,
    NtQuerySecurityAttributesToken => token::query_attributes,
    NtQuerySecurityPolicy => access::query_policy,
    NtQuerySecurityObject => object::query_security,
    NtQuerySemaphore => sync::query_semaphore,
    NtQuerySymbolicLinkObject => directory::query_symbolic_link,
    NtQuerySystemEnvironmentValueEx => system::environment_value,
    NtQuerySystemInformation => system::query,
    NtQuerySystemInformationEx => system::query_extended,
    NtQuerySystemTime => system::query_time,
    NtQueryTimer => timer::query,
    NtQueryTimerResolution => power::timer_resolution,
    NtQueryValueKey => registry::query_value,
    NtQueryVirtualMemory => memory::query,
    NtQueryVolumeInformationFile => file::query_volume,
    NtQueryWnfStateData => notification::query_state,
    NtQueryWnfStateNameInformation => notification::query_name,
    NtQueueApcThread => thread::queue_apc,
    NtQueueApcThreadEx => thread::queue_apc_extended,
    NtQueueApcThreadEx2 => thread::queue_apc_with_flags,
    NtRaiseException => process::raise_exception,
    NtRaiseHardError => system::raise_hard_error,
    NtReadFile => file::read_file,
    NtReadFileScatter => file::read_pages,
    NtReadVirtualMemory => memory::read,
    NtReadVirtualMemoryEx => memory::read_extended,
    NtReleaseKeyedEvent => sync::release_keyed_event,
    NtReleaseMutant => sync::release_mutant,
    NtReleaseSemaphore => sync::release_semaphore,
    NtReleaseWorkerFactoryWorker => completion::release_worker,
    NtRemoveIoCompletion => completion::take_one,
    NtRemoveIoCompletionEx => completion::take_several,
    NtRemoveProcessDebug => debug::detach,
    NtRenameKey => registry::rename_key,
    NtResetEvent => sync::reset_event,
    NtResetWriteWatch => memory::forget_writes,
    NtResumeProcess => process::resume_all,
    NtResumeThread => thread::resume,
    NtRollbackRegistryTransaction => registry::roll_back_transaction,
    NtRollbackTransaction => registry::roll_back_transaction,
    NtSecureConnectPort => lpc::connect_to_owner,
    NtSerializeBoot => system::count_boot,
    NtSetCachedSigningLevel => signing::set_level,
    NtSetCachedSigningLevel2 => signing::set_level_extended,
    NtSetContextThread => thread::set_context,
    NtSetDebugFilterState => system::set_debug_filter,
    NtSetEaFile => file::set_extended_attributes,
    NtSetEvent => sync::set_event,
    NtSetIRTimer => timer::set_resilient,
    NtSetInformationDebugObject => debug::set,
    NtSetInformationFile => file::set_information,
    NtSetInformationIoRing => ring::set,
    NtSetInformationJobObject => job::set,
    NtSetInformationKey => registry::set_key,
    NtSetInformationObject => object::set,
    NtSetInformationProcess => process::set,
    NtSetInformationThread => thread::set,
    NtSetInformationToken => token::set,
    NtSetInformationVirtualMemory => memory::advise,
    NtSetInformationWorkerFactory => completion::set_factory,
    NtSetIoCompletion => completion::post,
    NtSetIoCompletionEx => completion::post_reserved,
    NtSetSecurityObject => object::set_security,
    NtSetSystemInformation => system::set,
    NtSetSystemPowerState => power::refuse_power_change,
    NtSetSystemTime => system::set_time,
    NtSetThreadExecutionState => power::set_execution_state,
    NtSetTimer => timer::set,
    NtSetTimer2 => timer::set_high_resolution,
    NtSetTimerEx => timer::set_coalescable,
    NtSetTimerResolution => power::set_timer_resolution,
    NtSetUuidSeed => system::set_uuid_seed,
    NtSetValueKey => registry::set_value,
    NtSetVolumeInformationFile => file::set_volume,
    NtSetWnfProcessNotificationEvent => notification::set_event,
    NtShutdownSystem => power::refuse_power_change,
    NtShutdownWorkerFactory => completion::shut_down_factory,
    NtSignalAndWaitForSingleObject => sync::signal_and_wait,
    NtSubmitIoRing => ring::submit,
    NtSubscribeWnfStateChange => notification::subscribe,
    NtSuspendProcess => process::suspend,
    NtSuspendThread => thread::suspend,
    NtSystemDebugControl => system::control_debugger,
    NtTerminateJobObject => job::terminate,
    NtTerminateProcess => process::terminate,
    NtTerminateThread => thread::terminate,
    NtTestAlert => thread::test_alert,
    NtTraceControl => trace::control,
    NtTraceEvent => trace::event,
    NtUnloadDriver => system::unload_driver,
    NtUnloadKey => registry::unload_key,
    NtUnloadKey2 => registry::unload_key_with_flags,
    NtUnloadKeyEx => registry::unload_key_extended,
    NtUnlockFile => file::unlock,
    NtUnlockVirtualMemory => memory::unlock,
    NtUnmapViewOfSection => section::unmap_view,
    NtUnmapViewOfSectionEx => section::unmap_view_extended,
    NtUnsubscribeWnfStateChange => notification::unsubscribe,
    NtUpdateWnfStateData => notification::update_state,
    NtWaitForAlertByThreadId => thread::wait_for_alert,
    NtWaitForDebugEvent => debug::wait,
    NtWaitForKeyedEvent => sync::wait_for_keyed_event,
    NtWaitForMultipleObjects => sync::wait_for_several,
    NtWaitForMultipleObjects32 => sync::wait_for_several_narrow,
    NtWaitForSingleObject => sync::wait_for_one,
    NtWaitForWorkViaWorkerFactory => completion::wait_for_work,
    NtWorkerFactoryWorkerReady => completion::worker_ready,
    NtWriteFile => file::write_file,
    NtWriteFileGather => file::write_pages,
    NtWriteRequestData => lpc::write_request_data,
    NtWriteVirtualMemory => memory::write,
    NtYieldExecution => thread::yield_execution,
}

static SUBSYSTEM: [AtomicPtr<()>; SERVICE_COUNT] =
    [const { AtomicPtr::new(missing as *mut ()) }; SERVICE_COUNT];

unsafe extern "sysv64" fn guarded(frame: &mut Frame) -> u64 {
    if !is_known_to_subsystem()
        && let Some(subsystem) = &Session::current().subsystem
        && let Err(status) = subsystem.attach_thread()
    {
        tracing::error!(%status, "failed to attach thread to subsystem");
        return 0;
    }
    let entry = SUBSYSTEM[frame.number as u32 as usize].load(Ordering::Relaxed);
    let entry = unsafe { std::mem::transmute::<*mut (), RawEntry>(entry) };
    unsafe { entry(frame) }
}

pub(crate) fn install(ntdll: &FlatImage) -> rikka_nt_image::Result<()> {
    connect(ntdll, &implemented(), true)
}

pub(crate) fn connect(
    library: &FlatImage,
    implemented: &HashMap<&'static str, Entry>,
    returns_status: bool,
) -> rikka_nt_image::Result<()> {
    let is_traced = tracing::enabled!(target: TRACE_TARGET, tracing::Level::TRACE);
    let mut names = NAMES.write();
    for call in library.system_calls()? {
        if call.number as usize >= SERVICE_COUNT || !call.name.starts_with("Nt") {
            continue;
        }
        let entry = implemented.get(call.name).copied();
        let answers = match entry {
            Some(Entry(entry)) if !is_traced => entry,
            Some(_) => traced as RawEntry,
            None => missing,
        };
        if returns_status {
            register(call.number, answers);
        } else {
            SUBSYSTEM[call.number as usize].store(answers as *mut (), Ordering::Relaxed);
            register(call.number, guarded);
        }
        names.insert(
            call.number,
            Box::leak(Box::new(Named {
                name: call.name.to_owned(),
                entry,
                returns_status,
                address: call.address,
            })),
        );
    }
    Ok(())
}

fn arguments(frame: &Frame) -> String {
    let mut text = String::new();
    for index in 0..TRACED_ARGUMENTS {
        if index > 0 {
            text.push_str(", ");
        }
        match frame.argument(index) {
            Ok(value) => text.push_str(&format!("{value:#x}")),
            Err(_) => text.push('?'),
        }
    }
    text
}

fn named(frame: &Frame) -> Option<&'static Named> {
    NAMES.read().get(&(frame.number as u32)).copied()
}

unsafe extern "sysv64" fn missing(frame: &mut Frame) -> u64 {
    let Some(named) = named(frame) else {
        return NtStatus::INVALID_SYSTEM_SERVICE.0.into();
    };
    tracing::warn!("{}({}) is not implemented", named.name, arguments(frame));
    if named.returns_status {
        NtStatus::NOT_IMPLEMENTED.0.into()
    } else {
        0
    }
}

unsafe extern "sysv64" fn traced(frame: &mut Frame) -> u64 {
    let Some(Named {
        name,
        entry: Some(Entry(entry)),
        returns_status,
        ..
    }) = named(frame)
    else {
        return NtStatus::INVALID_SYSTEM_SERVICE.0.into();
    };
    let arguments = arguments(frame);
    let (process, thread) = (Process::current().host_id(), current_thread_id() / 8);
    let caller = format_args!("#{process}.{thread}");
    tracing::trace!(target: TRACE_TARGET, "{name}({arguments}) {caller}");
    let result = unsafe { entry(frame) };
    if *returns_status {
        let status = NtStatus(result as u32);
        tracing::trace!(target: TRACE_TARGET, "{name} = {status} {caller}");
    } else {
        tracing::trace!(target: TRACE_TARGET, "{name} = {result:#x} {caller}");
    }
    result
}
