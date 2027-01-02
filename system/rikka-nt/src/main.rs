mod log;
mod place;

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use rikka_dirs::Paths;
use rikka_nt_audio::sound_libraries;
use rikka_nt_drag::{drag_library, drag_receiver};
use rikka_nt_graphics::driver_libraries;
use rikka_nt_http_server::http_library;
use rikka_nt_ime::{input_method_library, input_method_values};
use rikka_nt_kernel::{Launch, choose_preferences};
use rikka_nt_licensing::licensing_library;
use rikka_nt_links::{links_library, links_values};
use rikka_nt_media::{media_library, media_values};
use rikka_nt_nvapi::{ngx_files, ngx_values, nvapi_libraries};
use rikka_nt_opengl::opengl_library;
use rikka_nt_restart::restart_library;
use rikka_nt_shared::Private;
use rikka_nt_toast::{toast_library, toast_values};
use rikka_nt_vulkan::{vulkan_driver, vulkan_driver_files, vulkan_driver_values, vulkan_library};
use rikka_nt_win32k::{WindowManager, receive_drags, serve_taskbar};
use rikka_shipped::Shipped;

use crate::place::Place;

#[global_allocator]
static HEAP: rikka_nt_shared::Heap = rikka_nt_shared::Heap;

const DRIVER_KERNEL: &str = "rikka-nt-ring0";
const DRIVER_KERNEL_FOLDER: Shipped = Shipped {
    variable: "RIKKA_NT_RING0_PATH",
    installed: "lib/rikka/nt",
};

const ALONE: &str = "--alone";
const WINDOW: &str = "--window";
const WITH_CHILDREN: &str = "--with-children";

const USAGE: &str =
    "usage: rikka-nt [--alone] [--with-children] [--window] <program.exe> [arguments]";

#[derive(Default)]
struct Wish {
    is_alone: bool,
    with_children: bool,
    has_window: bool,
    program: PathBuf,
    arguments: Vec<OsString>,
}

impl Wish {
    fn parse(arguments: impl Iterator<Item = OsString>) -> Option<Self> {
        let mut arguments = arguments;
        let mut wish = Self::default();
        loop {
            let argument = arguments.next()?;
            match argument.to_str() {
                Some(ALONE) => wish.is_alone = true,
                Some(WITH_CHILDREN) => wish.with_children = true,
                Some(WINDOW) => wish.has_window = true,
                _ => {
                    wish.program = argument.into();
                    wish.arguments = arguments.collect();
                    return Some(wish);
                }
            }
        }
    }
}

fn main() -> ExitCode {
    let _private = Private::enter();
    log::install("warn");
    let Some(wish) = Wish::parse(std::env::args_os().skip(1)) else {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    };
    match run(wish) {
        Ok(status) => ExitCode::from(status as u8),
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run(wish: Wish) -> Result<u32, Box<dyn std::error::Error>> {
    let paths = Paths::resolve()?;
    let place = Place::find(&paths)?;
    if let Some(choices) = place.choices {
        choose_preferences(choices);
    }
    let cache = paths.cache_dir().join("nt");
    receive_drags(drag_receiver());
    serve_taskbar(rikka_nt_taskbar::serve);
    let mut launch = Launch::new(
        place.root,
        cache.join("images"),
        place.runtime,
        wish.program,
    )
    .arguments(wish.arguments)
    .libraries(
        sound_libraries()
            .into_iter()
            .chain(driver_libraries())
            .chain([
                vulkan_library(),
                vulkan_driver(),
                opengl_library(),
                media_library(),
                input_method_library(),
                drag_library(),
                toast_library(),
                links_library(),
                restart_library(),
                http_library(),
                licensing_library(),
            ])
            .chain(nvapi_libraries()),
        cache.join("libraries"),
    )
    .values(media_values())
    .values(input_method_values())
    .values(toast_values())
    .values(links_values())
    .values(vulkan_driver_values())
    .host_files(vulkan_driver_files(&cache)?)
    .values(place.values)
    .driver_kernel(DRIVER_KERNEL_FOLDER.find(DRIVER_KERNEL))
    .shared_folders(place.folders)
    .alone(wish.is_alone)
    .with_children(wish.with_children)
    .in_window(wish.has_window);
    if let Some(base) = place.base {
        launch = launch.on(base);
    }
    if place.has_dlss {
        launch = launch.host_files(ngx_files()).values(ngx_values());
    }
    Ok(launch.run(|| WindowManager)?)
}
