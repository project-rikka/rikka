"""The hermetic launcher every Rikka test runs its program through."""

load("@nix//:paths.bzl", "NIX")
load("//bazel/nix:defs.bzl", "REALISED")
load("//bazel/platforms:defs.bzl", "GRAPHICS", "LANGUAGES")
load("//bazel/rust:lints.bzl", "LINT_ASPECTS", "lint_groups")
load("//bazel/shipped:defs.bzl", "SHIPPED_ENV")

LIBTEST = "libtest"

SHARED = "shared"

PROGRAM = "program"

_GRAPHICS_TAG = "gpu"

_RASTERIZER_THREADS = 2

_GRAPHICS_MEMORY = "16GB"

def _hermetic_test_impl(ctx):
    binary = ctx.attr.binary[DefaultInfo]
    executable = binary.files_to_run.executable
    launcher = ctx.actions.declare_file(ctx.label.name + ".sh")
    ctx.actions.expand_template(
        template = ctx.file._launcher,
        output = launcher,
        substitutions = {
            "{bash}": NIX["bash"],
            "{binary}": executable.short_path,
            "{fontconfig_file}": NIX["fontconfig_file"],
            "{jobs}": str(ctx.attr.jobs),
            "{lavapipe}": NIX["lavapipe"] if ctx.attr.graphics else "",
            "{limit}": str(ctx.attr.limit),
            "{rasterizer_threads}": str(_RASTERIZER_THREADS),
            "{path}": NIX["language_path"] if ctx.attr.languages else NIX["path"],
            "{runner}": ctx.attr.runner,
            "{ssl_cert_file}": NIX["ssl_cert_file"],
            "{xdg_data_dirs}": NIX["xdg_data_dirs"],
        },
        is_executable = True,
    )
    inherited = ctx.attr.binary[RunEnvironmentInfo] if RunEnvironmentInfo in ctx.attr.binary else RunEnvironmentInfo()
    environment = RunEnvironmentInfo(
        environment = SHIPPED_ENV | inherited.environment,
        inherited_environment = inherited.inherited_environment,
    )
    return [
        DefaultInfo(
            executable = launcher,
            runfiles = ctx.runfiles(files = [executable]).merge(binary.default_runfiles),
        ),
        OutputGroupInfo(**lint_groups(ctx.attr.binary)),
        environment,
    ]

_hermetic_test = rule(
    implementation = _hermetic_test_impl,
    test = True,
    doc = """Runs `binary` from the runfiles root with a scratch home, XDG and runtime tree and no session sockets.

    The `libtest` runner lists the binary's tests and runs each in its own process and scratch tree with
    `limit` seconds, up to `jobs` at once, timing each into the JUnit report Bazel asks for; the
    `shared` runner runs the listed tests in one process; the `program` runner runs the binary once.
    Both libtest runners keep only their shard's tests when Bazel shards the target. Test arguments
    reach the binary, and its environment is the binary's own. A Rust binary's
    clippy and rustfmt checks are the launcher's own output groups, so `--config=check` lints it
    through the launcher. A `graphics` program sees only lavapipe, the pinned Mesa's software Vulkan
    driver, unless `RIKKA_TEST_GPU=system` hands it this machine's drivers.
    """,
    attrs = {
        "binary": attr.label(
            aspects = LINT_ASPECTS,
            cfg = "target",
            executable = True,
            mandatory = True,
        ),
        "graphics": attr.bool(doc = "Whether the program needs a Vulkan device."),
        "jobs": attr.int(default = 1, doc = "Tests that run at once."),
        "languages": attr.bool(doc = "Whether the program needs the language toolchains on `PATH`."),
        "limit": attr.int(default = 60, doc = "Seconds each test may take."),
        "realised": attr.label_list(doc = "The Nix bundles the program runs on, from `REALISED`."),
        "runner": attr.string(default = PROGRAM, values = [LIBTEST, SHARED, PROGRAM]),
        "_launcher": attr.label(default = ":hermetic.sh.tpl", allow_single_file = True),
    },
)

def hermetic_test(name, languages = False, graphics = False, large = False, jobs = 1, shards = 1, tags = [], **kwargs):
    """The hermetic launcher of a test program; tests run only on Linux.

    Bazel runs the whole program as one remote action unless `shards` splits a libtest program's
    tests across that many actions, each paying its own runner start and cold driver shader cache.
    Each action asks for a CPU per test that runs at once, and a `graphics` program also for the
    threads of each test's software rasterizer and the memory its pipelines take. Bazel reserves
    them locally; BuildBuddy sizes remote test actions by its own prediction instead.

    Args:
        name: target name.
        languages: whether the program runs on the language toolchains.
        graphics: whether the program needs a Vulkan device; it runs on the graphics executors
            against lavapipe.
        large: the program is heavy (oracle sweeps, long simulations, exhaustive corpora); it runs
            only with `--config=full`.
        jobs: tests that run at once.
        shards: test actions a libtest program's tests are split across.
        tags: the launcher's tags.
        **kwargs: passed to the launcher rule.
    """
    platform = GRAPHICS if graphics else LANGUAGES if languages else []
    realised = [REALISED.graphics] if graphics else [REALISED.languages] if languages else []
    cpus = jobs * (_RASTERIZER_THREADS if graphics else 1)
    resources = {}
    if cpus > 1:
        tags = tags + ["cpu:%d" % cpus]
        resources["EstimatedCPU"] = str(cpus)
    if graphics:
        tags = tags + [_GRAPHICS_TAG]
        resources["EstimatedMemory"] = _GRAPHICS_MEMORY
    _hermetic_test(
        name = name,
        graphics = graphics,
        jobs = jobs,
        languages = languages,
        realised = realised,
        shard_count = shards if shards > 1 else None,
        size = "large" if large else "medium",
        tags = tags,
        exec_compatible_with = platform,
        exec_group_compatible_with = {"test": platform} if platform else {},
        exec_properties = resources,
        target_compatible_with = ["@platforms//os:linux"] + kwargs.pop("target_compatible_with", []),
        **kwargs
    )
