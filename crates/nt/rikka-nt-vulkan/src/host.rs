use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char};
use std::sync::OnceLock;

use rikka_nt_kernel::subsystem::{
    Answer, DriverFunction, HostFunction, Library, LibraryFunction, Manner, Width, driver_functions,
};
use rikka_nt_vulkan_registry::{COMMANDS, Command, Handles};
use rikka_vulkan::vk;

use crate::handles::{BEHIND, Converted};
use crate::{
    device, guests, instance, latency, memory, names, sharing, signals, submit, surface, swapchain,
};

#[derive(Clone, Copy, Debug)]
enum Needs {
    WhatTheHostDoes,
    OfInstance(&'static CStr),
    OfDevice(&'static [&'static CStr]),
}

use Needs::{OfDevice, OfInstance, WhatTheHostDoes};

#[derive(Clone, Copy, Debug)]
struct Own {
    address: usize,
    needs: Needs,
    is_narrow: bool,
}

macro_rules! commands {
    ($($needs:expr, $is_narrow:literal { $($name:ident => $function:path,)* })*) => {
        [$($((
            stringify!($name),
            Own {
                address: $function as *const () as usize,
                needs: $needs,
                is_narrow: $is_narrow,
            },
        ),)*)*]
    };
}

macro_rules! loaded {
    ($($name:ident)|+: $kind:ty) => {{
        let found: Option<*const ()> = None$(.or_else(|| crate::host::of_host(stringify!($name))))+;
        found.map(|address| unsafe { std::mem::transmute::<*const (), $kind>(address) })
    }};
}

pub(crate) use loaded;

const SWAPCHAIN: Needs = OfDevice(&[vk::Extension::KhrSwapchain.name()]);
const SURFACE: Needs = OfInstance(vk::Extension::KhrSurface.name());
const MORE_OF_SURFACE: Needs = OfInstance(vk::Extension::KhrGetSurfaceCapabilities2.name());
const EXCLUSIVE: Needs = OfDevice(&[vk::Extension::ExtFullScreenExclusive.name()]);
const RELEASING: Needs = OfDevice(&[
    c"VK_EXT_swapchain_maintenance1",
    vk::Extension::KhrSwapchainMaintenance1.name(),
]);

fn own_commands() -> HashMap<&'static str, Own> {
    HashMap::from(commands! {
        WhatTheHostDoes, false {
            vkGetInstanceProcAddr => instance_command,
            vkGetDeviceProcAddr => device_command,
            vkCreateInstance => instance::create,
            vkDestroyInstance => instance::destroy,
            vkEnumerateInstanceExtensionProperties => instance::extensions,
            vkEnumerateInstanceLayerProperties => instance::layers,
            vkCreateDebugUtilsMessengerEXT => instance::create_messenger,
            vkDestroyDebugUtilsMessengerEXT => instance::destroy_messenger,
            vkCreateDebugReportCallbackEXT => instance::create_messenger,
            vkDestroyDebugReportCallbackEXT => instance::destroy_messenger,
            vkEnumerateDeviceExtensionProperties => device::extensions,
            vkEnumerateDeviceLayerProperties => device::layers,
            vkGetPhysicalDeviceProperties2 => device::properties,
            vkGetPhysicalDeviceProperties2KHR => device::properties,
            vkCreateDevice => device::create,
            vkDestroyDevice => device::destroy,
            vkGetDeviceQueue => device::queue,
            vkGetDeviceQueue2 => device::queue_of,
            vkAllocateMemory => memory::allocate,
            vkFreeMemory => memory::free,
            vkCreateBuffer => sharing::create_buffer,
            vkCreateImage => sharing::create_image,
            vkDestroyImage => sharing::destroy_image,
            vkBindImageMemory2 => guests::bind,
            vkBindImageMemory2KHR => guests::bind,
            vkGetPhysicalDeviceExternalBufferProperties => sharing::buffer_properties,
            vkGetPhysicalDeviceExternalBufferPropertiesKHR => sharing::buffer_properties,
            vkGetPhysicalDeviceImageFormatProperties2 => sharing::image_properties,
            vkGetPhysicalDeviceImageFormatProperties2KHR => sharing::image_properties,
            vkGetPhysicalDeviceExternalSemaphoreProperties => signals::semaphore_properties,
            vkGetPhysicalDeviceExternalSemaphorePropertiesKHR => signals::semaphore_properties,
            vkGetPhysicalDeviceExternalFenceProperties => signals::fence_properties,
            vkGetPhysicalDeviceExternalFencePropertiesKHR => signals::fence_properties,
            vkCreateSemaphore => signals::create_semaphore,
            vkDestroySemaphore => signals::destroy_semaphore,
            vkCreateFence => signals::create_fence,
            vkDestroyFence => signals::destroy_fence,
            vkSignalSemaphore => signals::signal_semaphore,
            vkSignalSemaphoreKHR => signals::signal_semaphore,
            vkQueueSubmit => submit::submit,
            vkQueueSubmit2 => submit::submit_more,
            vkQueueSubmit2KHR => submit::submit_more,
            vkSetDebugUtilsObjectNameEXT => names::name,
            vkSetDebugUtilsObjectTagEXT => names::tag,
            vkDebugMarkerSetObjectNameEXT => names::mark_name,
            vkDebugMarkerSetObjectTagEXT => names::mark_tag,
            vkSetPrivateData => names::set_data,
            vkSetPrivateDataEXT => names::set_data,
            vkGetPrivateData => names::data,
            vkGetPrivateDataEXT => names::data,
        }
        WhatTheHostDoes, true {
            vkMapMemory => memory::map,
            vkMapMemory2 => memory::map_placed,
            vkMapMemory2KHR => memory::map_placed,
            vkUnmapMemory => memory::unmap,
            vkUnmapMemory2 => memory::unmap_placed,
            vkUnmapMemory2KHR => memory::unmap_placed,
        }
        OfDevice(const { &[vk::Extension::KhrExternalMemoryWin32.name()] }), false {
            vkGetMemoryWin32HandleKHR => memory::handle,
            vkGetMemoryWin32HandlePropertiesKHR => memory::handle_properties,
        }
        OfDevice(const { &[vk::Extension::KhrExternalSemaphoreWin32.name()] }), false {
            vkGetSemaphoreWin32HandleKHR => signals::semaphore_handle,
            vkImportSemaphoreWin32HandleKHR => signals::import_semaphore,
        }
        OfDevice(const { &[vk::Extension::KhrExternalFenceWin32.name()] }), false {
            vkGetFenceWin32HandleKHR => signals::fence_handle,
            vkImportFenceWin32HandleKHR => signals::import_fence,
        }
        OfInstance(vk::Extension::KhrWin32Surface.name()), false {
            vkCreateWin32SurfaceKHR => surface::create,
            vkGetPhysicalDeviceWin32PresentationSupportKHR => surface::is_shown,
        }
        SURFACE, false {
            vkDestroySurfaceKHR => surface::destroy,
            vkGetPhysicalDeviceSurfaceSupportKHR => surface::supports,
            vkGetPhysicalDeviceSurfaceCapabilitiesKHR => surface::capabilities,
            vkGetPhysicalDeviceSurfaceFormatsKHR => surface::formats,
            vkGetPhysicalDeviceSurfacePresentModesKHR => surface::modes,
            vkGetPhysicalDevicePresentRectanglesKHR => surface::rectangles,
        }
        MORE_OF_SURFACE, false {
            vkGetPhysicalDeviceSurfaceCapabilities2KHR => surface::more_capabilities,
            vkGetPhysicalDeviceSurfaceFormats2KHR => surface::more_formats,
        }
        EXCLUSIVE, false {
            vkAcquireFullScreenExclusiveModeEXT => surface::take_screen,
            vkReleaseFullScreenExclusiveModeEXT => surface::take_screen,
            vkGetDeviceGroupSurfacePresentModes2EXT => surface::more_group_modes,
        }
        SURFACE, false {
            vkGetPhysicalDeviceSurfacePresentModes2EXT => surface::more_modes,
        }
        SWAPCHAIN, false {
            vkGetDeviceGroupPresentCapabilitiesKHR => surface::group_capabilities,
            vkGetDeviceGroupSurfacePresentModesKHR => surface::group_modes,
            vkCreateSwapchainKHR => swapchain::create,
            vkDestroySwapchainKHR => swapchain::destroy,
            vkGetSwapchainImagesKHR => swapchain::images,
            vkAcquireNextImageKHR => swapchain::acquire,
            vkAcquireNextImage2KHR => swapchain::acquire_next,
            vkQueuePresentKHR => swapchain::present,
        }
        OfDevice(const { &[vk::Extension::KhrPresentWait.name()] }), false {
            vkWaitForPresentKHR => swapchain::wait_for_present,
        }
        OfDevice(const { &[vk::Extension::KhrPresentWait2.name()] }), false {
            vkWaitForPresent2KHR => swapchain::wait_for_present_2,
        }
        OfDevice(const { &[vk::Extension::NvLowLatency2.name()] }), false {
            vkSetLatencySleepModeNV => latency::set_mode,
            vkLatencySleepNV => latency::sleep,
            vkSetLatencyMarkerNV => latency::mark,
            vkGetLatencyTimingsNV => latency::timings,
            vkQueueNotifyOutOfBandNV => latency::note_queue,
        }
        RELEASING, false {
            vkReleaseSwapchainImagesEXT => swapchain::release_images,
            vkReleaseSwapchainImagesKHR => swapchain::release_images,
        }
        OfDevice(const { &[vk::Extension::ExtHdrMetadata.name()] }), false {
            vkSetHdrMetadataEXT => swapchain::describe_light,
        }
    })
}

const GLOBAL: [&CStr; 5] = [
    c"vkGetInstanceProcAddr",
    c"vkCreateInstance",
    c"vkEnumerateInstanceExtensionProperties",
    c"vkEnumerateInstanceLayerProperties",
    c"vkEnumerateInstanceVersion",
];

const HIDDEN: [&CStr; 7] = [
    c"vkGetMemoryFdKHR",
    c"vkGetMemoryFdPropertiesKHR",
    c"vkGetSemaphoreFdKHR",
    c"vkImportSemaphoreFdKHR",
    c"vkGetFenceFdKHR",
    c"vkImportFenceFdKHR",
    c"vkGetImageDrmFormatModifierPropertiesEXT",
];

pub(crate) fn loader() -> Option<&'static rikka_vulkan::Entry> {
    static LOADER: OnceLock<Option<rikka_vulkan::Entry>> = OnceLock::new();
    LOADER
        .get_or_init(|| {
            unsafe { rikka_vulkan::Entry::load() }
                .inspect_err(|error| tracing::error!("failed to load Vulkan: {error}"))
                .ok()
        })
        .as_ref()
}

fn find_in(instance: vk::Instance, name: &CStr) -> Option<*const ()> {
    let found = unsafe { loader()?.get_instance_proc_addr(instance, name) };
    found.map(|function| function as *const ())
}

pub(crate) fn of_host(name: &str) -> Option<*const ()> {
    let name = CString::new(name).ok()?;
    find_in(instance::latest(), &name).or_else(|| find_in(vk::Instance::null(), &name))
}

fn own(name: &str) -> Option<&'static Own> {
    static OWN: OnceLock<HashMap<&'static str, Own>> = OnceLock::new();
    OWN.get_or_init(own_commands)
        .get(name)
        .filter(|own| !own.is_narrow || Width::of_process() == Width::Narrow)
}

fn find(name: &'static str) -> Option<*const ()> {
    match own(name) {
        Some(own) => Some(own.address as *const ()),
        None => of_host(name),
    }
}

fn find_for_loader(name: &'static str) -> Option<*const ()> {
    match name {
        "vkGetInstanceProcAddr" => Some(loader_instance_command as *const ()),
        "vkGetDeviceProcAddr" => Some(loader_device_command as *const ()),
        name => find(name),
    }
}

/// Who programs call the commands through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Door {
    /// Our own library.
    Library,
    /// The loader of Windows, which writes to the handles we give it.
    Loader,
}

pub(crate) fn answering(command: &'static Command, door: Door) -> DriverFunction {
    const FLOATS: [&[usize]; 16] = [
        &[],
        &[0],
        &[1],
        &[0, 1],
        &[2],
        &[0, 2],
        &[1, 2],
        &[0, 1, 2],
        &[3],
        &[0, 3],
        &[1, 3],
        &[0, 1, 3],
        &[2, 3],
        &[0, 2, 3],
        &[1, 2, 3],
        &[0, 1, 2, 3],
    ];
    DriverFunction {
        name: command.name,
        answer: Answer::Host(HostFunction {
            find: match door {
                Door::Library => find,
                Door::Loader => find_for_loader,
            },
            count: command.count(),
            floats: command.floats,
            longs: command.longs(),
            ignored: command.ignored(),
            manner: match (door, command.handles()) {
                (Door::Library, _) | (Door::Loader, Handles::None) => Manner::Direct,
                (Door::Loader, Handles::First) => Manner::Behind(BEHIND),
                (Door::Loader, Handles::Within) => Manner::Converted,
            },
            conversion: Some(Box::leak(Box::new(Converted(command)))),
        }),
        floats: FLOATS[command.floats as usize % FLOATS.len()],
    }
}

fn functions(door: Door) -> Vec<DriverFunction> {
    let commands = COMMANDS.iter();
    commands.map(|command| answering(command, door)).collect()
}

type Addresses = HashMap<&'static str, u64>;

fn addresses(door: Door) -> &'static Addresses {
    static OF_LIBRARY: OnceLock<Addresses> = OnceLock::new();
    static FOR_LOADER: OnceLock<Addresses> = OnceLock::new();
    let known = match door {
        Door::Library => &OF_LIBRARY,
        Door::Loader => &FOR_LOADER,
    };
    known.get_or_init(|| {
        let addresses = driver_functions(&functions(door)).unwrap_or_else(|status| {
            tracing::error!(%status, "failed to make commands of Vulkan");
            Vec::new()
        });
        let names = COMMANDS.iter().map(|command| command.name);
        names.zip(addresses).collect()
    })
}

unsafe fn address_if(
    door: Door,
    name: *const c_char,
    is_there: impl FnOnce(&CStr, Needs) -> bool,
) -> u64 {
    if name.is_null() {
        return 0;
    }
    let name = unsafe { CStr::from_ptr(name) };
    let known = name.to_str().ok().filter(|_| !HIDDEN.contains(&name));
    let known = known.and_then(|text| {
        let needs = own(text).map_or(WhatTheHostDoes, |own| own.needs);
        Some((*addresses(door).get(text)?, needs))
    });
    match known {
        Some((address, needs)) if is_there(name, needs) => address,
        Some(_) => 0,
        None => {
            tracing::debug!(?name, "unknown command of Vulkan");
            0
        }
    }
}

unsafe extern "C" fn instance_command(instance: vk::Instance, name: *const c_char) -> u64 {
    unsafe { command_of_instance(Door::Library, instance, name) }
}

pub(crate) unsafe extern "C" fn loader_instance_command(
    instance: vk::Instance,
    name: *const c_char,
) -> u64 {
    unsafe { command_of_instance(Door::Loader, instance, name) }
}

unsafe fn command_of_instance(door: Door, instance: vk::Instance, name: *const c_char) -> u64 {
    let is_there = |name: &CStr, needs: Needs| {
        if instance.is_null() {
            return GLOBAL.contains(&name);
        }
        match needs {
            WhatTheHostDoes => find_in(instance, name).is_some(),
            OfInstance(extension) => instance::has(instance, extension),
            OfDevice(_) => true,
        }
    };
    unsafe { address_if(door, name, is_there) }
}

unsafe extern "C" fn device_command(device: vk::Device, name: *const c_char) -> u64 {
    unsafe { command_of_device(Door::Library, device, name) }
}

unsafe extern "C" fn loader_device_command(device: vk::Device, name: *const c_char) -> u64 {
    unsafe { command_of_device(Door::Loader, device, name) }
}

unsafe fn command_of_device(door: Door, device: vk::Device, name: *const c_char) -> u64 {
    let is_there = |name: &CStr, needs: Needs| {
        device::known(device).is_some_and(|device| match needs {
            WhatTheHostDoes => device.finds(name),
            OfInstance(_) => false,
            OfDevice(extensions) => extensions.iter().any(|name| device.has(name)),
        })
    };
    unsafe { address_if(door, name, is_there) }
}

/// The library programs load, with the commands the loader of Windows exports.
#[must_use]
pub fn vulkan_library() -> Library {
    const SHOWING: [&str; 5] = ["Surface", "Swapchain", "Present", "NextImage", "Display"];
    let is_exported = |name: &str| {
        let is_extension = name
            .bytes()
            .rev()
            .take(2)
            .all(|letter| letter.is_ascii_uppercase());
        !is_extension || name.ends_with("KHR") && SHOWING.iter().any(|part| name.contains(part))
    };
    let exported = functions(Door::Library)
        .into_iter()
        .filter(|function| is_exported(function.name));
    Library {
        name: "vulkan-1.dll",
        exports: (1..)
            .zip(exported)
            .map(|(ordinal, function)| LibraryFunction {
                name: Some(function.name),
                ordinal,
                function,
            })
            .collect(),
        imports: Vec::new(),
        version: None,
    }
}
