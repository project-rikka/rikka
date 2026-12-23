use std::path::{Path, PathBuf};
use std::process::Command;

use cc::Build;

use crate::{archive, c, cpp, run, sources};

const FEATURES: [&str; 3] = ["BUI_GPU", "BUI_IMAGE_SVG", "BUI_TEXT_FREETYPE"];

const FREETYPE_OPTIONS: [(&str, &str); 2] = [
    ("FT_CONFIG_OPTIONS_H", "<bui_ftoption.h>"),
    ("FT_CONFIG_MODULES_H", "<bui_ftmodule.h>"),
];

const PROTOCOLS: [(&str, &str); 3] = [
    (
        "xdg-decoration-unstable-v1",
        "protocols/unstable/xdg-decoration/xdg-decoration-unstable-v1.xml",
    ),
    ("xdg-shell", "protocols/stable/xdg-shell/xdg-shell.xml"),
    (
        "wlr-layer-shell-unstable-v1",
        "wlr/wlr-layer-shell-unstable-v1.xml",
    ),
];

const CORE: [&str; 32] = [
    "BLI_assert.c",
    "BLI_dynstr.c",
    "BLI_ghash.c",
    "BLI_ghash_utils.c",
    "BLI_linklist.c",
    "BLI_memarena.c",
    "BLI_mempool.c",
    "array_utils_c.c",
    "bui_system_stubs.c",
    "bui_threads.c",
    "endian_switch.c",
    "fnmatch.c",
    "gsqueue.c",
    "guardedalloc.c",
    "hash_mm2.c",
    "hash_mm3.c",
    "listbase.c",
    "math_base.c",
    "math_color.c",
    "math_geom.c",
    "math_matrix_c.c",
    "math_rotation_c.c",
    "math_vector.c",
    "matrix_invert.c",
    "rct.c",
    "sort_utils.c",
    "stack.c",
    "string.c",
    "string_cursor_utf8.c",
    "string_utf8.c",
    "svd_m3.c",
    "wcwidth/wcwidth.c",
];

const FREETYPE: [&str; 15] = [
    "autofit/autofit.c",
    "base/ftbase.c",
    "base/ftbbox.c",
    "base/ftbitmap.c",
    "base/ftdebug.c",
    "base/ftinit.c",
    "base/ftmm.c",
    "base/ftsystem.c",
    "cff/cff.c",
    "pshinter/pshinter.c",
    "psaux/psaux.c",
    "psnames/psnames.c",
    "sfnt/sfnt.c",
    "smooth/smooth.c",
    "truetype/truetype.c",
];

const KIT: [&str; 48] = [
    "a11y/a11y_off.c",
    "anim/anim_off.c",
    "audio/audio.c",
    "audio/sound.c",
    "image/anim.c",
    "image/cache.c",
    "image/draw.c",
    "image/filetype.c",
    "image/format_svg.c",
    "image/imbuf.c",
    "image/loader.c",
    "image/movie.c",
    "image/play.c",
    "image/video.c",
    "kit_color.c",
    "kit_core.c",
    "kit_custom.c",
    "kit_draw.c",
    "kit_filebrowser.c",
    "kit_fling.c",
    "kit_frame.c",
    "kit_icons_data.c",
    "kit_icons_svg.c",
    "kit_ime.c",
    "kit_ime_win32.c",
    "kit_json.c",
    "kit_menus.c",
    "kit_nodes.c",
    "kit_regions.c",
    "kit_textarea.c",
    "kit_theme.c",
    "kit_theme_presets.c",
    "kit_touch.c",
    "kit_views.c",
    "kit_widgets.c",
    "kit_window_linux.c",
    "kit_window_null.c",
    "kit_window_wayland.c",
    "kit_window_win32.c",
    "kit_window_x11.c",
    "screen/area.c",
    "screen/screen_draw.c",
    "screen/screen_edit.c",
    "screen/screen_geometry.c",
    "screen/screen_layout.c",
    "screen/screen_node.c",
    "screen/screen_ops.c",
    "shell/shell_off.c",
];

const GPU: [&str; 9] = [
    "gpu_d3d11.c",
    "gpu_d3d12.c",
    "gpu_device.c",
    "gpu_dx.c",
    "gpu_effect.c",
    "gpu_fonts.c",
    "gpu_gl.c",
    "gpu_null.c",
    "gpu_raster.c",
];

const KIT_LIBRARIES: [&str; 5] = [
    "nanosvg/blender_nanosvg.c",
    "nanosvg/blender_raster.c",
    "wayland_dynload/wayland_dynload_client.c",
    "wayland_dynload/wayland_dynload_cursor.c",
    "wayland_dynload/wayland_dynload_utils.c",
];

struct Tree {
    root: PathBuf,
    wayland: PathBuf,
}

impl Tree {
    fn core(&self, build: &mut Build) {
        for folder in [
            "core",
            "core/include",
            "core/intern",
            "core/intern/atomic",
            "core/intern/wcwidth",
            "types/dna/include",
        ] {
            build.include(self.root.join(folder));
        }
    }

    fn freetype(&self, build: &mut Build) {
        for folder in ["bui", "include"] {
            build.include(self.root.join("gpu/extern/freetype").join(folder));
        }
        for (name, value) in FREETYPE_OPTIONS {
            build.define(name, value);
        }
    }

    fn kit(&self, build: &mut Build) {
        self.core(build);
        self.freetype(build);
        for folder in [
            "gpu/include",
            "kit/extern/nanosvg",
            "kit/extern/wayland_dynload",
            "kit/include",
            "kit/intern",
        ] {
            build.include(self.root.join(folder));
        }
        build.include(&self.wayland);
        features(build);
    }
}

pub fn bui(protocols: &Path) {
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("build scripts have OUT_DIR"));
    let tree = Tree {
        root: archive("BUI"),
        wayland: out.join("wayland"),
    };
    std::fs::create_dir_all(&tree.wayland).expect("the glue's folder is made");
    let glue = PROTOCOLS.map(|(name, path)| protocol(&protocols.join(path), name, &tree.wayland));

    let mut kit = c("gnu11");
    tree.kit(&mut kit);
    kit.opt_level(2)
        .define("BUI_WINDOW_WAYLAND", None)
        .define("BUI_WINDOW_X11", None)
        .files(KIT.map(|source| tree.root.join("kit/intern").join(source)))
        .files(KIT_LIBRARIES.map(|source| tree.root.join("kit/extern").join(source)))
        .files(glue);
    kit.compile("bui_kit");

    let mut kit_cpp = cpp("gnu++20");
    tree.kit(&mut kit_cpp);
    kit_cpp
        .opt_level(2)
        .files(sources(&tree.root.join("kit/intern/blender"), "cc"));
    kit_cpp.compile("bui_kit_cpp");

    let mut gpu = c("gnu11");
    tree.core(&mut gpu);
    tree.freetype(&mut gpu);
    features(&mut gpu);
    gpu.opt_level(3)
        .include(tree.root.join("gpu/include"))
        .define("BUI_GPU_GL", "1")
        .define("BUI_SLUG_DEFAULT", "1")
        .define("BUI_TEXT_FT", "1")
        .files(GPU.map(|source| tree.root.join("gpu/intern").join(source)));
    gpu.compile("bui_gpu");

    let mut freetype = c("gnu11");
    tree.freetype(&mut freetype);
    freetype
        .opt_level(3)
        .define("FT2_BUILD_LIBRARY", None)
        .files(FREETYPE.map(|source| tree.root.join("gpu/extern/freetype/src").join(source)));
    freetype.compile("bui_freetype");

    let mut core = c("gnu11");
    tree.core(&mut core);
    core.opt_level(3)
        .flag("-funsigned-char")
        .flag("-include")
        .flag(tree.root.join("core/intern/bui_c_compat.h"))
        .files(CORE.map(|source| tree.root.join("core/intern").join(source)));
    core.compile("bui_core");

    let mut core_cpp = cpp("gnu++20");
    tree.core(&mut core_cpp);
    core_cpp.opt_level(3).flag("-funsigned-char").files(
        [
            "bui_blender_c.cc",
            "expr_pylike_eval.cc",
            "string_search.cc",
        ]
        .map(|source| tree.root.join("core/intern").join(source)),
    );
    core_cpp.compile("bui_core_cpp");
}

fn features(build: &mut Build) {
    for feature in FEATURES {
        build.define(feature, None);
    }
}

fn protocol(definition: &Path, name: &str, out: &Path) -> PathBuf {
    let generate = |mode: &str, file: String| {
        let path = out.join(file);
        run(Command::new("wayland-scanner")
            .arg(mode)
            .arg(definition)
            .arg(&path));
        path
    };
    generate("client-header", format!("{name}-client-protocol.h"));
    generate("private-code", format!("{name}-client-protocol.c"))
}
