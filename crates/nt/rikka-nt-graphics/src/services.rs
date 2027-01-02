use std::collections::HashMap;

use rikka_nt_abi::{Guid, NtStatus};
use rikka_nt_kernel::subsystem::{DONE, Entry, Reply, User, device_interfaces};

use crate::adapter::Adapter;
use crate::fences::SharedFence;
use crate::gpu::Gpu;
use crate::kmt::{
    AdapterInformation, EnumerateAdapters, OpenByContext, OpenByIdentifier, OpenByName,
    QueryAdapter, QueryFeature, QueryMemory,
};
use crate::shared::SharedMemory;
use crate::{
    adapter, allocation, beat, composition, fences, ownership, primary, protection, schedule,
    statistics,
};

/// The system calls of the graphics kernel.
pub fn services() -> HashMap<&'static str, Entry> {
    composition::prepare();
    rikka_nt_kernel::services! {
        NtCreateCompositionInputSink => composition::create_sink,
        NtCloseCompositionInputSink => composition::close_sink,
        NtQueryCompositionInputSink => composition::sink_queues,
        NtQueryCompositionInputSinkLuid => composition::sink_identifier,
        NtQueryCompositionInputSinkViewId => composition::sink_view,
        NtQueryCompositionInputIsImplicit => composition::is_sink_implicit,
        NtFlipObjectAddContent => composition::add_content,
        NtFlipObjectAddPoolBuffer => composition::add_buffer,
        NtFlipObjectCreate => composition::create_flips,
        NtFlipObjectDisconnectEndpoint => composition::leave_flips,
        NtFlipObjectEnablePresentStatisticsType => composition::want_reports,
        NtFlipObjectOpen => composition::open_flips,
        NtFlipObjectPresentCancel => composition::cancel_presents,
        NtFlipObjectQueryBufferAvailableEvent => composition::event_of_buffer,
        NtFlipObjectQueryEndpointConnected => composition::is_connected,
        NtFlipObjectQueryLostEvent => composition::lost_event_of_flips,
        NtFlipObjectQueryNextMessageToProducer => composition::next_report,
        NtFlipObjectReadNextMessageToProducer => composition::read_report,
        NtFlipObjectRemoveContent => composition::remove_content,
        NtFlipObjectRemovePoolBuffer => composition::remove_buffer,
        NtFlipObjectSetContent => composition::set_content,
        NtDCompositionBoostCompositorClock => composition::accept_choice,
        NtDCompositionCommitChannel => composition::commit_channel,
        NtDCompositionCreateAndBindSharedSection => composition::create_section,
        NtDCompositionAddCrossDeviceVisualChild => composition::add_foreign_child,
        NtDCompositionRemoveCrossDeviceVisualChild => composition::remove_foreign_child,
        NtDCompositionCreateSharedResourceHandle => composition::create_shared,
        NtDCompositionCreateChannel => composition::create_channel,
        NtDCompositionDestroyChannel => composition::destroy_channel,
        NtDCompositionEnableMMCSS => composition::accept_choice,
        NtDCompositionGetBatchId => composition::batch_identifier,
        NtDCompositionGetDeletedResources => composition::deleted_resources,
        NtDCompositionGetFrameStatistics => composition::frame_statistics,
        NtDCompositionProcessChannelBatchBuffer => composition::process_batch,
        NtDCompositionReleaseAllResources => composition::release_all,
        NtDCompositionSetChannelCommitCompletionEvent => composition::set_completion_event,
        NtDCompositionSetChannelConnectionId => composition::set_connection,
        NtDCompositionSyncWait => composition::accept_choice,
        NtDCompositionSynchronize => composition::synchronize,
        NtDCompositionTelemetrySetApplicationId => composition::accept_application,
        NtDCompositionWaitForChannel => composition::wait_for_channel,
        NtDCompositionWaitForCompositorClock => composition::wait_for_clock,
        NtUserCreateDCompositionHwndTarget => composition::create_target,
        NtUserDestroyDCompositionHwndTarget => composition::destroy_target,
        NtUserGetDCompositionHwndBitmap => composition::open_window_picture,
        NtBindCompositionSurface => composition::bind,
        NtCreateCompositionSurfaceHandle => composition::create,
        NtNotifyPresentToCompositionSurface => composition::note_present,
        NtUnBindCompositionSurface => composition::unbind,
        NtDxgkEnumAdapters3 => enumerate_filtered_adapters,
        NtDxgkGetProperties => is_not_supported,
        NtDxgkIsFeatureEnabled => is_feature_enabled,
        NtDxgkSetProperties => is_not_supported,
        NtGdiDdDDISetProcessDeviceRemovalSupport => schedule::accept,
        NtGdiDdDDIConfigureSharedResource => schedule::accept,
        NtGdiDdDDIFlushHeapTransitions => schedule::accept,
        NtGdiDdDDICreateContext => schedule::create_context,
        NtGdiDdDDICreateContextVirtual => schedule::create_context,
        NtGdiDdDDICreateDevice => schedule::create_device,
        NtGdiDdDDICreateSynchronizationObject => fences::create,
        NtGdiDdDDIDestroyContext => schedule::accept,
        NtGdiDdDDIDestroyDevice => schedule::accept,
        NtGdiDdDDIOpenSynchronizationObject => fences::open,
        NtGdiDdDDIDestroySynchronizationObject => fences::destroy,
        NtGdiDdDDIGetDeviceState => schedule::device_state,
        NtGdiDdDDIPresent => composition::present,
        NtGdiDdDDIPresentRedirected => composition::present_textures,
        NtGdiDdDDISignalSynchronizationObjectFromCpu => fences::signal_from_program,
        NtGdiDdDDIWaitForSynchronizationObjectFromCpu => fences::wait_from_program,
        NtGdiDdDDIQueryClockCalibration => schedule::calibrate,
        NtGdiDdDDICreatePagingQueue => schedule::create_paging_queue,
        NtGdiDdDDIDestroyPagingQueue => schedule::accept,
        NtGdiDdDDISignalSynchronizationObjectFromGpu => schedule::signal,
        NtGdiDdDDISignalSynchronizationObjectFromGpu2 => schedule::signal_all,
        NtGdiDdDDIWaitForSynchronizationObjectFromGpu => schedule::wait,
        NtTokenManagerCreateCompositionTokenHandle => composition::create_token,
        NtTokenManagerCreateFlipObjectTokenHandle => composition::create_flip_token,
        NtQueryCompositionSurfaceStatistics => composition::statistics,
        NtGdiDdDDISetQueuedLimit => schedule::limit_queued,
        NtGdiDdDDIShareObjects => fences::share,
        NtGdiDdDDIOpenSyncObjectFromNtHandle2 => fences::open_shared,
        NtGdiDdDDIGetSharedPrimaryHandle => primary::share,
        NtGdiDdDDISetVidPnSourceOwner => ownership::take,
        NtGdiDdDDISetVidPnSourceOwner1 => ownership::take,
        NtGdiDdDDISetVidPnSourceOwner2 => ownership::take,
        NtGdiDdDDIReleaseProcessVidPnSourceOwners => ownership::release,
        NtGdiDdDDICheckVidPnExclusiveOwnership => schedule::accept,
        NtGdiDdDDICheckExclusiveOwnership => ownership::is_taken,
        NtGdiDdDDICheckMonitorPowerState => schedule::accept,
        NtGdiDdDDIQueryVidPnExclusiveOwnership => ownership::query,
        NtGdiDdDDICreateAllocation => allocation::create,
        NtGdiDdDDIDestroyAllocation => allocation::destroy,
        NtGdiDdDDIDestroyAllocation2 => allocation::destroy,
        NtGdiDdDDIQueryResourceInfo => allocation::describe_numbered,
        NtGdiDdDDIQueryResourceInfoFromNtHandle => allocation::describe,
        NtGdiDdDDIOpenResource => allocation::open_numbered,
        NtGdiDdDDIOpenResource2 => allocation::open_numbered,
        NtGdiDdDDIOpenResourceFromNtHandle => allocation::open,
        NtGdiDdDDIOpenNtHandleFromName => allocation::open_named::<SharedMemory>,
        NtGdiDdDDIOpenSyncObjectNtHandleFromName => allocation::open_named::<SharedFence>,
        NtGdiDdDDIOpenBundleObjectNtHandleFromName => allocation::open_bundle,
        NtGdiDdDDICreateKeyedMutex => allocation::create_turns,
        NtGdiDdDDICreateKeyedMutex2 => allocation::create_turns_with_data,
        NtGdiDdDDIOpenKeyedMutex => allocation::open_turns,
        NtGdiDdDDIOpenKeyedMutex2 => allocation::open_turns_with_data,
        NtGdiDdDDIDestroyKeyedMutex => allocation::destroy_turns,
        NtGdiDdDDIAcquireKeyedMutex => allocation::take_turn,
        NtGdiDdDDIAcquireKeyedMutex2 => allocation::take_turn_with_data,
        NtGdiDdDDIReleaseKeyedMutex => allocation::leave_turn,
        NtGdiDdDDIReleaseKeyedMutex2 => allocation::leave_turn_with_data,
        NtGdiDdDDICloseAdapter => close_adapter,
        NtGdiDdDDIEnumAdapters2 => enumerate_adapters,
        NtGdiDdDDIEnumAdapters3 => enumerate_filtered_adapters,
        NtGdiDdDDIOpenAdapterFromHdc => open_adapter_of_context,
        NtGdiDdDDIOpenAdapterFromLuid => open_adapter,
        NtGdiDdDDIOpenAdapterFromDeviceName => open_adapter_of_name,
        NtGdiDdDDIWaitForVerticalBlankEvent => beat::wait,
        NtGdiDdDDIWaitForVerticalBlankEvent2 => beat::wait,
        NtGdiDdDDIGetScanLine => beat::line,
        NtGdiGetSuggestedOPMProtectedOutputArraySize => protection::room,
        NtGdiCreateOPMProtectedOutputs => protection::outputs,
        NtGdiDdDDIQueryVideoMemoryInfo => query_memory,
        NtGdiDdDDIQueryStatistics => statistics::query,
        NtGdiDdDDIGetMemoryBudgetTarget => is_not_supported,
        NtGdiDdDDIGetYieldPercentage => is_not_supported,
        NtGdiDdDDICacheHybridQueryValue => is_not_supported,
        NtGdiDdDDICreateOutputDupl => is_not_supported,
        NtGdiDdDDIGetCachedHybridQueryValue => is_not_supported,
        NtGdiDdDDISetContextInProcessSchedulingPriority => schedule::accept,
        NtGdiDdDDISetContextSchedulingPriority => schedule::accept,
        NtGdiDdDDISetAllocationPriority => schedule::accept,
        NtGdiDdDDIChangeVideoMemoryReservation => schedule::accept,
        NtGdiDdDDIMarkDeviceAsError => schedule::accept,
        NtGdiDdDDIQueryAdapterInfo => query_adapter,
    }
}

fn is_not_supported(_request: u64) -> Reply {
    Err(NtStatus::NOT_SUPPORTED)
}

fn is_feature_enabled(query: User<QueryFeature>) -> Reply {
    let asked = query.read()?;
    query.write(QueryFeature {
        version: 0,
        flags: 0,
        ..asked
    })?;
    DONE
}

fn enumerate_adapters(request: User<EnumerateAdapters>) -> Reply {
    let mut asked = request.read()?;
    let known: &[Adapter] = match Gpu::current() {
        Some(_) => &Adapter::ALL,
        None => &[],
    };
    if asked.adapters != 0 {
        if (asked.count as usize) < known.len() {
            return Err(NtStatus::BUFFER_TOO_SMALL);
        }
        for (index, adapter) in known.iter().enumerate() {
            User::new(asked.adapters)
                .at(index)
                .write(AdapterInformation {
                    adapter: adapter.handle(),
                    identifier: adapter.identifier(),
                    source_count: adapter.source_count(),
                    prefers_precise_regions: 0,
                })?;
        }
    }
    asked.count = known.len() as u32;
    request.write(asked)?;
    DONE
}

fn enumerate_filtered_adapters(request: User<u64>) -> Reply {
    enumerate_adapters(request.byte_offset(8).cast())
}

fn open_adapter(request: User<OpenByIdentifier>) -> Reply {
    let mut asked = request.read()?;
    let found = Adapter::from_identifier(asked.identifier);
    asked.adapter = found.ok_or(NtStatus::INVALID_PARAMETER)?.handle();
    request.write(asked)?;
    DONE
}

fn open_adapter_of_context(request: User<OpenByContext>) -> Reply {
    let mut asked = request.read()?;
    asked.adapter = Adapter::Card.handle();
    asked.identifier = Adapter::Card.identifier();
    asked.source = 0;
    request.write(asked)?;
    DONE
}

fn open_adapter_of_name(request: User<OpenByName>) -> Reply {
    const CLASSES: [Guid; 2] = [
        Guid::new("5b45201d-f2f2-4f3b-85bb-30ff1f953599"),
        Guid::new("1ca05180-a699-450a-9a0c-de4fbe3ddd89"),
    ];
    let mut asked = request.read()?;
    let name = User::<u16>::new(asked.name).read_text()?;
    let is_known = CLASSES
        .into_iter()
        .flat_map(device_interfaces)
        .any(|path| path.eq_ignore_ascii_case(&name));
    if !is_known {
        return Err(NtStatus::OBJECT_NAME_NOT_FOUND);
    }
    asked.adapter = Adapter::Card.handle();
    asked.identifier = Adapter::Card.identifier();
    request.write(asked)?;
    DONE
}

fn close_adapter(_request: User<u32>) -> Reply {
    DONE
}

fn query_memory(request: User<QueryMemory>) -> Reply {
    let asked = request.read()?;
    let gpu = Gpu::current().ok_or(NtStatus::NOT_FOUND)?;
    let (budget, used) = gpu.memory_use(asked.is_shared == 0);
    request.write(QueryMemory {
        budget,
        used,
        reserved: 0,
        reservable: budget / 2,
        ..asked
    })?;
    DONE
}

fn query_adapter(request: User<QueryAdapter>) -> Reply {
    let asked = request.read()?;
    let adapter = Adapter::from_handle(asked.adapter).ok_or(NtStatus::INVALID_PARAMETER)?;
    adapter::query(adapter, asked.question, asked.data, asked.len)?;
    DONE
}
