"""Rikka's Rust rules: the project's edition, lints, profiles and RUNPATH on every crate."""

load("@rules_rust//rust:defs.bzl", "rust_binary", "rust_doc", "rust_library", "rust_proc_macro", "rust_test")
load("//bazel/config:linkage.bzl", "LINKAGE")
load("//bazel/rust:cranelift.bzl", "CRANELIFT")
load("//bazel/rust:lints.bzl", "program_lints")
load("//bazel/shipped:defs.bzl", "SHIPPED_ENV")
load("//bazel/test:defs.bzl", "LIBTEST", "SHARED", "hermetic_test")

_VERSION = "0.1.0"

_EDITION = "2024"

_LINTS = Label("//bazel/rust:lints")

_CHROMIUM_LAUNCHER = Label("//engine/chromium:launcher")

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

def _crate(kwargs, cranelift, linked = False, test = False):
    rustc_flags = kwargs.pop("rustc_flags", []) + _profile(cranelift, test)
    if linked:
        rustc_flags = rustc_flags + LINKAGE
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

def _with_chromium(kwargs):
    return kwargs | {
        "data": kwargs.get("data", []) + [str(_CHROMIUM_LAUNCHER)],
        "env": kwargs.get("env", {}) | {
            "RIKKA_CHROMIUM_PATH": "{}/{}".format(_CHROMIUM_LAUNCHER.package, _CHROMIUM_LAUNCHER.name),
        },
    }

def rikka_binary(name, cranelift = True, chromium = False, **kwargs):
    """An executable linked with the session's RUNPATH.

    Its sources are `src/**/*.rs` with `src/main.rs` as the crate root unless named. The
    executable is tagged `program`, which `--config=check` filters out, and `<name>_lint` holds its
    clippy and rustfmt checks, so a check lints the program without linking it.

    Args:
        name: target name and the built executable's file name.
        cranelift: whether development builds use the Cranelift backend.
        chromium: the program starts the Chromium engine, which `RIKKA_CHROMIUM_PATH` names through the development launcher.
        **kwargs: passed to `rust_binary`.
    """
    kwargs = _layout(kwargs, "src", "src/main.rs")
    if chromium:
        kwargs = _with_chromium(kwargs)
    kwargs["env"] = SHIPPED_ENV | kwargs.get("env", {})
    kwargs["tags"] = kwargs.get("tags", []) + [_PROGRAM]
    rust_binary(name = name, **_crate(kwargs, cranelift, linked = True))
    program_lints(
        name = name + "_lint",
        program = ":" + name,
        tags = [tag for tag in kwargs["tags"] if tag == "manual"],
        testonly = kwargs.get("testonly", False),
    )

def rikka_test(name, gpu = False, chromium = False, shared = False, large = False, limit = 60, shards = 1, **kwargs):
    """A crate's test binary, run hermetically and remotely.

    Its sources are `tests/**/*.rs` with `tests/<name>.rs` as the crate root, and every other
    file under `tests/` is its data, unless `srcs`, `crate_root` or `data` say otherwise.
    `<name>` is the hermetic launcher; it runs every test of the `<name>_bin` binary in its own
    process and scratch tree with `limit` seconds, several at once unless `shared`, as one test
    action, or `shards` actions, that may take Bazel's `long` timeout.

    Args:
        name: target name.
        gpu: the tests need a Vulkan device; they run on the graphics executors against lavapipe.
        chromium: the tests start the Chromium engine, which `RIKKA_CHROMIUM_PATH` names through the development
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
    if chromium:
        kwargs = _with_chromium(kwargs)
    tags = kwargs.pop("tags", [])
    visibility = kwargs.pop("visibility", None)
    rust_test(
        name = name + "_bin",
        tags = tags + [_WRAPPED],
        target_compatible_with = _TESTED_ON,
        **_crate(kwargs, cranelift = False, linked = True, test = True)
    )
    hermetic_test(
        name = name,
        binary = ":" + name + "_bin",
        graphics = gpu or chromium,
        jobs = 1 if shared else _TEST_JOBS,
        large = large,
        limit = limit,
        runner = SHARED if shared else LIBTEST,
        shards = shards,
        tags = tags,
        timeout = "long",
        visibility = visibility,
    )
