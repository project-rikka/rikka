use rikka_vulkan::vk;

use crate::handles::Handles;
use crate::host::loaded;

fn known(kind: vk::ObjectType, handle: u64) -> Option<u64> {
    match kind {
        vk::ObjectType::SURFACE_KHR
        | vk::ObjectType::SWAPCHAIN_KHR
        | vk::ObjectType::DEBUG_UTILS_MESSENGER_EXT
        | vk::ObjectType::DEBUG_REPORT_CALLBACK_EXT => None,
        vk::ObjectType::INSTANCE
        | vk::ObjectType::PHYSICAL_DEVICE
        | vk::ObjectType::DEVICE
        | vk::ObjectType::QUEUE
        | vk::ObjectType::COMMAND_BUFFER => Some(Handles.resolve(handle)),
        _ => Some(handle),
    }
}

fn reported(kind: vk::DebugReportObjectTypeEXT) -> vk::ObjectType {
    match kind {
        vk::DebugReportObjectTypeEXT::SURFACE_KHR => vk::ObjectType::SURFACE_KHR,
        vk::DebugReportObjectTypeEXT::SWAPCHAIN_KHR => vk::ObjectType::SWAPCHAIN_KHR,
        vk::DebugReportObjectTypeEXT::DEBUG_REPORT_CALLBACK_EXT => {
            vk::ObjectType::DEBUG_REPORT_CALLBACK_EXT
        }
        kind => vk::ObjectType::from_raw(kind.as_raw()),
    }
}

pub(crate) unsafe extern "C" fn name(
    device: vk::Device,
    asked: *const vk::DebugUtilsObjectNameInfoEXT<'_>,
) -> vk::Result {
    let mut asked = unsafe { *asked };
    let set = loaded!(vkSetDebugUtilsObjectNameEXT: vk::PFN_vkSetDebugUtilsObjectNameEXT);
    match (known(asked.object_type, asked.object_handle), set) {
        (Some(handle), Some(set)) => {
            asked.object_handle = handle;
            unsafe { set(device, &raw const asked) }
        }
        _ => vk::Result::SUCCESS,
    }
}

pub(crate) unsafe extern "C" fn tag(
    device: vk::Device,
    asked: *const vk::DebugUtilsObjectTagInfoEXT<'_>,
) -> vk::Result {
    let mut asked = unsafe { *asked };
    let set = loaded!(vkSetDebugUtilsObjectTagEXT: vk::PFN_vkSetDebugUtilsObjectTagEXT);
    match (known(asked.object_type, asked.object_handle), set) {
        (Some(handle), Some(set)) => {
            asked.object_handle = handle;
            unsafe { set(device, &raw const asked) }
        }
        _ => vk::Result::SUCCESS,
    }
}

pub(crate) unsafe extern "C" fn mark_name(
    device: vk::Device,
    asked: *const vk::DebugMarkerObjectNameInfoEXT<'_>,
) -> vk::Result {
    let mut asked = unsafe { *asked };
    let set = loaded!(vkDebugMarkerSetObjectNameEXT: vk::PFN_vkDebugMarkerSetObjectNameEXT);
    match (known(reported(asked.object_type), asked.object), set) {
        (Some(object), Some(set)) => {
            asked.object = object;
            unsafe { set(device, &raw const asked) }
        }
        _ => vk::Result::SUCCESS,
    }
}

pub(crate) unsafe extern "C" fn mark_tag(
    device: vk::Device,
    asked: *const vk::DebugMarkerObjectTagInfoEXT<'_>,
) -> vk::Result {
    let mut asked = unsafe { *asked };
    let set = loaded!(vkDebugMarkerSetObjectTagEXT: vk::PFN_vkDebugMarkerSetObjectTagEXT);
    match (known(reported(asked.object_type), asked.object), set) {
        (Some(object), Some(set)) => {
            asked.object = object;
            unsafe { set(device, &raw const asked) }
        }
        _ => vk::Result::SUCCESS,
    }
}

pub(crate) unsafe extern "C" fn set_data(
    device: vk::Device,
    kind: vk::ObjectType,
    object: u64,
    slot: vk::PrivateDataSlot,
    data: u64,
) -> vk::Result {
    let set = loaded!(vkSetPrivateData: vk::PFN_vkSetPrivateData);
    match (known(kind, object), set) {
        (Some(object), Some(set)) => unsafe { set(device, kind, object, slot, data) },
        _ => vk::Result::SUCCESS,
    }
}

pub(crate) unsafe extern "C" fn data(
    device: vk::Device,
    kind: vk::ObjectType,
    object: u64,
    slot: vk::PrivateDataSlot,
    data: *mut u64,
) {
    let get = loaded!(vkGetPrivateData: vk::PFN_vkGetPrivateData);
    match (known(kind, object), get) {
        (Some(object), Some(get)) => unsafe { get(device, kind, object, slot, data) },
        _ => unsafe { *data = 0 },
    }
}
