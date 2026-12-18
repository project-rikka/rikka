"""Rikka's Rust rules: the project's edition, lints, profiles and RUNPATH on every crate."""

load("@rules_rust//rust:defs.bzl", "rust_binary", "rust_doc", "rust_library", "rust_proc_macro", "rust_shared_library", "rust_test")
load("//bazel/config:linkage.bzl", "linkage")
load("//bazel/rust:cranelift.bzl", "CRANELIFT")
load("//bazel/rust:lints.bzl", "program_lints")
load("//bazel/shipped:defs.bzl", "SHIPPED_ENV")
load("//bazel/test:defs.bzl", "LIBTEST", "SHARED", "hermetic_test")

_VERSION = "0.1.0"

_EDITION = "2024"

_LINTS = Label("//bazel/rust:lints")

_GECKO_LAUNCHER = Label("//engine/gecko:launcher")

_PROGRAM = "program"

_CHECKED = [
    "-Cdebuginfo=line-tables-only",
    "-Cdebug-assertions=on",
    "-Coverflow-checks=on",
    "-Zshare-generics=y",
    "-Zmir-move-elimination=yes",
]

_DEVELOPMENT = ["-Copt-level=1"] + _CHECKED

_TEST_DEVELOPMENT = ["-Copt-level=0"] + _CHECKED

_LINK_ARG = "-Clink-arg="

_LOCALES = "RIKKA_LOCALES"

_TESTED_ON = ["@platforms//os:linux"]

_WRAPPED = "wrapped"

_TEST_JOBS = 4

def _profile(cranelift, test):
    development = select({
        Label("//bazel/config:fastbuild"): _TEST_DEVELOPMENT if test else _DEVELOPMENT,
        "//conditions:default": [],
    })
    if not cranelift:
        return development
    return development + select({
        Label("//bazel/config:cranelift"): [CRANELIFT],
        "//conditions:default": [],
    })

def _layout(kwargs, folder, crate_root):
    layout = {}
    if "srcs" not in kwargs:
        layout["srcs"] = native.glob([folder + "/**/*.rs"])
    if "crate_root" not in kwargs:
        layout["crate_root"] = crate_root
    return kwargs | layout

def _crate(kwargs, cranelift, link = None, test = False):
    rustc_flags = kwargs.pop("rustc_flags", []) + _profile(cranelift, test)
    if link != None:
        rustc_flags = rustc_flags + link
    rustc_env = dict(kwargs.pop("rustc_env", {}))
    compile_data = kwargs.pop("compile_data", [])
    locales = native.glob(["locales/*.toml"], allow_empty = True)
    if locales:
        rustc_env[_LOCALES] = " ".join(sorted([locale.rpartition("/")[2] for locale in locales]))
        compile_data = compile_data + locales
    return kwargs | {
        "compile_data": compile_data,
        "edition": _EDITION,
        "lint_config": _LINTS,
        "rustc_env": rustc_env,
        "rustc_flags": rustc_flags,
        "version": _VERSION,
    }

def rikka_library(name, cranelift = True, **kwargs):
    """A Rust library compiled with the project's settings.

    Its sources are `src/**/*.rs` with `src/lib.rs` as the crate root unless `srcs` or
    `crate_root` say otherwise. A public library also gets `<name>_doc`, its documentation
    built with warnings denied.

    Args:
        name: target name; its crate name replaces `-` with `_` unless `crate_name` says otherwise.
        cranelift: whether development builds use the Cranelift backend.
        **kwargs: passed to `rust_library`.
    """
    public = "//visibility:public" in kwargs.get("visibility", [])
    kwargs = _layout(kwargs, "src", "src/lib.rs")
    rust_library(name = name, **_crate(kwargs, cranelift))
    if public:
        rust_doc(
            name = name + "_doc",
            crate = ":" + name,
            rustdoc_flags = ["-Dwarnings"],
            tags = ["manual"],
            testonly = kwargs.get("testonly", False),
        )

def rikka_proc_macro(name, **kwargs):
    """A procedural macro crate compiled with the project's settings.

    Its sources are `src/**/*.rs` with `src/lib.rs` as the crate root unless named.

    Args:
        name: target name.
        **kwargs: passed to `rust_proc_macro`.
    """
    kwargs = _layout(kwargs, "src", "src/lib.rs")
    rust_proc_macro(name = name, **_crate(kwargs, cranelift = False))

def _with_gecko(kwargs):
    return kwargs | {
        "data": kwargs.get("data", []) + [str(_GECKO_LAUNCHER)],
        "env": kwargs.get("env", {}) | {
            "RIKKA_GECKO_PATH": "{}/{}".format(_GECKO_LAUNCHER.package, _GECKO_LAUNCHER.name),
        },
    }

def rikka_binary(name, cranelift = True, gecko = False, **kwargs):
    """An executable linked with the session's RUNPATH.

    Its sources are `src/**/*.rs` with `src/main.rs` as the crate root unless named. The
    executable is tagged `program`, which `--config=check` filters out, and `<name>_lint` holds its
    clippy and rustfmt checks, so a check lints the program without linking it.

    Args:
        name: target name and the built executable's file name.
        cranelift: whether development builds use the Cranelift backend.
        gecko: the program starts Gecko, which `RIKKA_GECKO_PATH` names through the development launcher.
        **kwargs: passed to `rust_binary`.
    """
    kwargs = _layout(kwargs, "src", "src/main.rs")
    if gecko:
        kwargs = _with_gecko(kwargs)
    kwargs["env"] = SHIPPED_ENV | kwargs.get("env", {})
    kwargs["tags"] = kwargs.get("tags", []) + [_PROGRAM]
    rust_binary(name = name, **_crate(kwargs, cranelift, linkage(executable = True, prefix = _LINK_ARG)))
    program_lints(
        name = name + "_lint",
        program = ":" + name,
        tags = [tag for tag in kwargs["tags"] if tag == "manual"],
        testonly = kwargs.get("testonly", False),
    )

def rikka_shared_library(name, soname, cranelift = True, **kwargs):
    """A C-ABI shared library linked with the session's RUNPATH.

    Its sources are `src/**/*.rs` with `src/lib.rs` as the crate root unless named. On Windows
    it is `<crate name>.dll` beside its COFF import library `<crate name>.dll.lib`, which both
    MSVC and MinGW linkers read.

    Args:
        name: target name; the crate name replaces `-` with `_` unless `crate_name` says otherwise.
        soname: the ELF `DT_SONAME` the library is loaded by, such as `librikka.so.0`.
        cranelift: whether development builds use the Cranelift backend.
        **kwargs: passed to `rust_shared_library`.
    """
    crate_name = kwargs.get("crate_name", name.replace("-", "_"))
    import_library = "$(BINDIR)/{}/{}.dll.lib".format(native.package_name(), crate_name)
    rustc_flags = kwargs.pop("rustc_flags", []) + select({
        "@platforms//os:windows": ["-Clink-arg=-Wl,--out-implib=" + import_library],
        "//conditions:default": ["-Clink-arg=-Wl,-soname," + soname],
    })
    kwargs = _layout(kwargs | {"rustc_flags": rustc_flags}, "src", "src/lib.rs")
    rust_shared_library(name = name, **_crate(kwargs, cranelift, linkage(executable = False, prefix = _LINK_ARG)))

def rikka_test(name, gpu = False, gecko = False, shared = False, large = False, limit = 60, shards = 1, **kwargs):
    """A crate's test binary, run hermetically and remotely.

    Its sources are `tests/**/*.rs` with `tests/<name>.rs` as the crate root, and every other
    file under `tests/` is its data, unless `srcs`, `crate_root` or `data` say otherwise.
    `<name>` is the hermetic launcher; it runs every test of the `<name>_bin` binary in its own
    process and scratch tree with `limit` seconds, several at once unless `shared`, as one test
    action, or `shards` actions, that may take Bazel's `long` timeout.

    Args:
        name: target name.
        gpu: the tests need a Vulkan device; they run on the graphics executors against lavapipe.
        gecko: the tests start Gecko, which `RIKKA_GECKO_PATH` names through the development
            launcher; they run on the graphics executors, which carry the engine's libraries.
        shared: run every test in one process.
        large: the tests are heavy (oracle sweeps, long simulations, exhaustive corpora); they run
            only with `--config=full`.
        limit: seconds each test may take.
        shards: test actions the tests are split across, for suites long enough to outweigh a
            runner start and a cold driver shader cache per action.
        **kwargs: passed to `rust_test`.
    """
    kwargs = _layout(kwargs, "tests", "tests/" + name + ".rs")
    if "data" not in kwargs:
        kwargs = kwargs | {"data": native.glob(["tests/**"], allow_empty = True, exclude = ["tests/**/*.rs"])}
    if gecko:
        kwargs = _with_gecko(kwargs)
    tags = kwargs.pop("tags", [])
    visibility = kwargs.pop("visibility", None)
    rust_test(
        name = name + "_bin",
        tags = tags + [_WRAPPED],
        target_compatible_with = _TESTED_ON,
        **_crate(kwargs, cranelift = False, link = linkage(executable = True, prefix = _LINK_ARG), test = True)
    )
    hermetic_test(
        name = name,
        binary = ":" + name + "_bin",
        graphics = gpu or gecko,
        jobs = 1 if shared else _TEST_JOBS,
        large = large,
        limit = limit,
        runner = SHARED if shared else LIBTEST,
        shards = shards,
        tags = tags,
        timeout = "long",
        visibility = visibility,
    )
