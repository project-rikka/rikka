use std::ffi::{CStr, c_char};
use std::path::Path;
use std::{fs, io};

use rikka_nt_kernel::subsystem::{
    Answer, DriverFunction, HostFile, HostFunction, Library, LibraryFunction, Manner, RegistryRoot,
    RegistryValue, ValueData,
};
use rikka_nt_vulkan_registry::command;
use rikka_vulkan::vk;

use crate::host::{Door, answering, loader_instance_command};

const LIBRARY: &str = "rikkavk.dll";
const MANIFEST: &str = "rikkavk.json";
const MANIFEST_PLACE: &str = "C:\\Windows\\System32\\rikkavk.json";

const GET_COMMAND: &str = "vk_icdGetInstanceProcAddr";
const GET_PHYSICAL_COMMAND: &str = "vk_icdGetPhysicalDeviceProcAddr";
const NEGOTIATE: &str = "vk_icdNegotiateLoaderICDInterfaceVersion";

unsafe extern "C" fn physical_command(instance: vk::Instance, name: *const c_char) -> u64 {
    if name.is_null() {
        return 0;
    }
    let known = unsafe { CStr::from_ptr(name) }.to_str().ok();
    let known = known.and_then(command);
    if known.is_some_and(|command| command.is_of_physical_device) {
        unsafe { loader_instance_command(instance, name) }
    } else {
        0
    }
}

unsafe extern "C" fn negotiate(version: *mut u32) -> vk::Result {
    const WITH_PHYSICAL_COMMANDS: u32 = 4;
    const LATEST: u32 = 5;
    let version = unsafe { &mut *version };
    *version = LATEST.min(*version);
    if *version < WITH_PHYSICAL_COMMANDS {
        return vk::Result::ERROR_INCOMPATIBLE_DRIVER;
    }
    vk::Result::SUCCESS
}

fn find(name: &'static str) -> Option<*const ()> {
    Some(match name {
        GET_COMMAND => loader_instance_command as *const (),
        GET_PHYSICAL_COMMAND => physical_command as *const (),
        NEGOTIATE => negotiate as *const (),
        _ => return None,
    })
}

fn asking(name: &'static str) -> Option<DriverFunction> {
    let asked = answering(command("vkGetInstanceProcAddr")?, Door::Loader);
    let Answer::Host(function) = asked.answer else {
        return None;
    };
    let answer = Answer::Host(HostFunction { find, ..function });
    Some(DriverFunction {
        name,
        answer,
        ..asked
    })
}

fn negotiating() -> DriverFunction {
    DriverFunction {
        name: NEGOTIATE,
        answer: Answer::Host(HostFunction {
            find,
            count: 1,
            floats: 0,
            longs: 0,
            ignored: 0,
            manner: Manner::Direct,
            conversion: None,
        }),
        floats: &[],
    }
}

/// The driver for programs that bring the loader of Vulkan along.
#[must_use]
pub fn vulkan_driver() -> Library {
    let asking = [GET_COMMAND, GET_PHYSICAL_COMMAND]
        .into_iter()
        .filter_map(asking);
    let functions = asking.chain([negotiating()]);
    Library {
        name: LIBRARY,
        exports: (1..)
            .zip(functions)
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

/// Tells loaders of Vulkan where the description of the driver is.
#[must_use]
pub fn vulkan_driver_values() -> Vec<RegistryValue> {
    const PLACES: [&str; 2] = ["SOFTWARE", "SOFTWARE\\WOW6432Node"];
    let values = PLACES.map(|place| RegistryValue {
        root: RegistryRoot::Machine,
        key: format!("{place}\\Khronos\\Vulkan\\Drivers"),
        name: MANIFEST_PLACE,
        data: ValueData::Number(0),
    });
    values.into()
}

/// The description of the driver for loaders of Vulkan, which is kept in a
/// folder of the host.
pub fn vulkan_driver_files(folder: &Path) -> io::Result<Vec<HostFile>> {
    const FOLDERS: [&str; 2] = ["System32", "SysWOW64"];
    let (major, minor) = (
        vk::API_VERSION_1_4 >> 22 & 0x7f,
        vk::API_VERSION_1_4 >> 12 & 0x3ff,
    );
    let manifest = format!(
        "{{\n    \"file_format_version\": \"1.0.0\",\n    \"ICD\": {{\n        \
         \"library_path\": \".\\\\{LIBRARY}\",\n        \
         \"api_version\": \"{major}.{minor}.0\"\n    }}\n}}\n"
    );
    let file = folder.join(MANIFEST);
    if fs::read(&file).ok().as_deref() != Some(manifest.as_bytes()) {
        fs::create_dir_all(folder)?;
        let fresh = folder.join(format!("{MANIFEST}.{}", std::process::id()));
        fs::write(&fresh, manifest)?;
        fs::rename(&fresh, &file)?;
    }
    let files = FOLDERS.map(|place| HostFile {
        place: format!("Windows\\{place}\\{MANIFEST}"),
        file: file.clone(),
    });
    Ok(files.into())
}
