use rikka_nt_com::{Guid, HResult, class_object, status_of};
use rikka_nt_kernel::function_table;
use rikka_nt_kernel::subsystem::{DriverFunction, Library, LibraryFunction, User, library_import};

use crate::{activation, device, path, shell};

pub(crate) const DEVICES: &str = "MMDevAPI.dll";
pub(crate) const SESSIONS: &str = "AudioSes.dll";
pub(crate) const TASK_ALLOCATE: &str = "CoTaskMemAlloc";
const MARSHALER: &str = "CoCreateFreeThreadedMarshaler";
const COM: (&str, &[&str]) = ("combase.dll", &[TASK_ALLOCATE, MARSHALER]);

pub(crate) fn marshaler_factory() -> Option<u64> {
    library_import(DEVICES, MARSHALER).or_else(|| library_import(SESSIONS, MARSHALER))
}

fn exports(functions: &[DriverFunction], numbers: &[(u16, bool)]) -> Vec<LibraryFunction> {
    functions
        .iter()
        .zip(numbers)
        .map(|(function, (ordinal, is_named))| LibraryFunction {
            name: is_named.then_some(function.name),
            ordinal: *ordinal,
            function: *function,
        })
        .collect()
}

/// What Windows programs load for sound.
#[must_use]
pub fn sound_libraries() -> [Library; 2] {
    let devices = function_table! {
        CleanupDeviceAPI => nothing,
        InitializeDeviceAPI => nothing,
        MMDeviceGetDeviceEnumerator => device::enumerator_of_library,
        RegisterForMediaCallback => no_media_events,
        UnregisterMediaCallback => no_more_media_events,
        MMDeviceGetPolicyConfig => no_policy,
        ActivateAudioInterfaceAsync => activation::activate,
        mmdDevGetInterfaceIdFromMMDevice => path::of_device,
        mmdDevGetMMDeviceFromInterfaceId => path::device,
        mmdDevGetMMDeviceIdFromInterfaceId => path::id,
        mmdDevGetInterfaceIdFromMMDeviceId => path::of_id,
        DllCanUnloadNow => stays,
        DllGetClassObject => class_of,
    };
    let sessions = function_table! {
        DllCanUnloadNow => stays,
        DllGetActivationFactory => no_factory,
        DllGetClassObject => shell::class_of,
    };
    [
        Library {
            name: DEVICES,
            exports: exports(
                devices,
                &[
                    (2, false),
                    (3, false),
                    (5, false),
                    (10, false),
                    (11, false),
                    (14, false),
                    (17, true),
                    (21, false),
                    (23, false),
                    (25, false),
                    (28, false),
                    (35, true),
                    (36, true),
                ],
            ),
            imports: vec![COM],
            version: None,
        },
        Library {
            name: SESSIONS,
            exports: exports(sessions, &[(8, true), (9, true), (10, true)]),
            imports: vec![COM],
            version: None,
        },
    ]
}

fn nothing() -> u32 {
    HResult::OK.0
}

fn no_media_events(_events: u32, _callback: u64) -> u32 {
    HResult::OK.0
}

fn no_more_media_events(_callback: u64) -> u32 {
    HResult::OK.0
}

fn no_policy(to: User<u64>) -> u32 {
    let _ = rikka_nt_kernel::subsystem::Width::of_process().write(to.address(), 0);
    HResult::NOT_IMPLEMENTED.0
}

fn stays() -> u32 {
    HResult::FALSE.0
}

fn no_factory(_name: u64, to: User<u64>) -> u32 {
    let _ = rikka_nt_kernel::subsystem::Width::of_process().write(to.address(), 0);
    HResult::CLASS_NOT_AVAILABLE.0
}

fn class_of(class: User<Guid>, id: User<Guid>, to: User<u64>) -> u32 {
    let done = || {
        if class.read()? != device::ENUMERATOR_CLASS {
            return Err(HResult::CLASS_NOT_AVAILABLE);
        }
        class_object(device::enumerator, &id.read()?, to)
    };
    status_of(done())
}
