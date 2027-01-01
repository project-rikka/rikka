use std::collections::HashMap;
use std::ffi::CStr;
use std::sync::OnceLock;

use rikka_nt_kernel::function_table;
use rikka_nt_kernel::subsystem::{
    Answer, DriverFunction, HostFunction, Library, LibraryFunction, Manner, Width, allocate_static,
    call_function, driver_functions, library_import,
};

use crate::commands::COMMANDS;
use crate::egl::display;
use crate::order::ORDER;
use crate::{buffers, context, drawable, narrow, pbuffer, wgl};

const LIBRARY: &str = "rikkaogl.dll";
pub(crate) const CREATE_CONTEXT: &str = "wglCreateContext";
pub(crate) const MAKE_CURRENT: &str = "wglMakeCurrent";
pub(crate) const DESCRIBE_FORMAT: &str = "wglDescribePixelFormat";
const IMPORTS: [(&str, &[&str]); 2] = [
    (
        "opengl32.dll",
        &[
            CREATE_CONTEXT,
            MAKE_CURRENT,
            DESCRIBE_FORMAT,
            pbuffer::SET_FORMAT,
        ],
    ),
    (
        "user32.dll",
        &[
            pbuffer::CREATE_WINDOW,
            pbuffer::DESTROY_WINDOW,
            pbuffer::GET_DC,
            pbuffer::RELEASE_DC,
        ],
    ),
];

pub(crate) fn enter(function: &str, arguments: &[u64]) -> u64 {
    let Some(address) = library_import(LIBRARY, function) else {
        return 0;
    };
    call_function(address, arguments).unwrap_or_default()
}

#[derive(Debug)]
pub(crate) struct Command {
    name: &'static str,
    function: HostFunction,
}

pub(crate) const fn command(
    name: &'static str,
    count: u8,
    floats: u32,
    longs: u32,
    ignored: u32,
) -> Command {
    Command {
        name,
        function: HostFunction {
            find,
            count,
            floats,
            longs,
            ignored,
            manner: Manner::Direct,
            conversion: None,
        },
    }
}

fn find(name: &'static str) -> Option<*const ()> {
    display()?.address_of(name)
}

fn own_commands() -> Vec<DriverFunction> {
    let commands = function_table! {
        glFlush => drawable::flush,
        glFinish => drawable::finish,
        glDebugMessageCallback => context::set_listener,
        glDebugMessageCallbackARB => context::set_listener,
        glDebugMessageCallbackKHR => context::set_listener,
    };
    let mut commands = commands.to_vec();
    if Width::of_process() == Width::Narrow {
        let mut narrow = narrow::commands();
        narrow.extend(buffers::commands());
        commands.retain(|own| !narrow.iter().any(|other| other.name == own.name));
        commands.extend(narrow);
    }
    commands
}

fn answering(command: &'static Command, own: &[DriverFunction]) -> DriverFunction {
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
    let own = own.iter().find(|function| function.name == command.name);
    own.copied().unwrap_or(DriverFunction {
        name: command.name,
        answer: Answer::Host(command.function),
        floats: FLOATS[command.function.floats as usize % FLOATS.len()],
    })
}

fn addresses() -> &'static HashMap<&'static str, u64> {
    static ADDRESSES: OnceLock<HashMap<&'static str, u64>> = OnceLock::new();
    ADDRESSES.get_or_init(|| {
        let own = own_commands();
        let commands = COMMANDS.iter().map(|command| answering(command, &own));
        let functions: Vec<_> = commands.chain(wgl::commands()).collect();
        let addresses = driver_functions(&functions).unwrap_or_else(|status| {
            tracing::error!(%status, "failed to make commands of OpenGL");
            Vec::new()
        });
        let names = functions.iter().map(|function| function.name);
        names.zip(addresses).collect()
    })
}

pub(crate) fn table() -> u64 {
    static TABLE: OnceLock<u64> = OnceLock::new();
    *TABLE.get_or_init(|| {
        let addresses = ORDER
            .iter()
            .map(|name| addresses().get(name).copied().unwrap_or_default());
        let mut bytes = Vec::new();
        Width::of_process().append(&mut bytes, ORDER.len() as u64);
        addresses.for_each(|address| Width::of_process().append(&mut bytes, address));
        bytes.resize(bytes.len().next_multiple_of(size_of::<u64>()), 0);
        let words: Vec<_> = bytes
            .as_chunks()
            .0
            .iter()
            .map(|word| u64::from_le_bytes(*word))
            .collect();
        allocate_static(&words).unwrap_or_else(|status| {
            tracing::error!(%status, "failed to list commands of OpenGL");
            0
        })
    })
}

fn command_at(name: u64) -> u64 {
    if name == 0 {
        return 0;
    }
    let name = unsafe { CStr::from_ptr(name as *const _) };
    let found = name.to_str().ok().and_then(|name| addresses().get(name));
    if found.is_none() {
        tracing::debug!(?name, "unknown command of OpenGL");
    }
    found.copied().unwrap_or_default()
}

fn validate_version(_version: u32) -> bool {
    true
}

fn no_layer() -> u32 {
    0
}

/// The driver `opengl32.dll` loads.
#[must_use]
pub fn opengl_library() -> Library {
    let functions = function_table! {
        DrvCopyContext [3],
        DrvCreateContext => context::create,
        DrvCreateLayerContext => context::create_for_layer,
        DrvDeleteContext => context::delete,
        DrvDescribeLayerPlane => no_layer,
        DrvDescribePixelFormat => drawable::describe_format,
        DrvGetLayerPaletteEntries => no_layer,
        DrvGetProcAddress => command_at,
        DrvPresentBuffers => drawable::present,
        DrvRealizeLayerPalette => no_layer,
        DrvReleaseContext => context::release,
        DrvSetCallbackProcs => context::take_callbacks,
        DrvSetContext => context::set,
        DrvSetLayerPaletteEntries => no_layer,
        DrvSetPixelFormat => drawable::set_format,
        DrvShareLists => context::share,
        DrvSwapBuffers => drawable::swap,
        DrvSwapLayerBuffers => drawable::swap_layer,
        DrvValidateVersion => validate_version,
    };
    Library {
        name: LIBRARY,
        exports: (1..)
            .zip(functions)
            .map(|(ordinal, function)| LibraryFunction {
                name: Some(function.name),
                ordinal,
                function: *function,
            })
            .collect(),
        imports: IMPORTS.to_vec(),
        version: None,
    }
}
