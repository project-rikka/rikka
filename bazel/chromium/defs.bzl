"""Unpacks the released Chromium engine and wraps it for development runs."""

load("@nix//:paths.bzl", "NIX")
load("//bazel/nix:defs.bzl", "REALISED", "realising")
load("//bazel/platforms:defs.bzl", "GRAPHICS")

FOLDER = "rikka-chromium"

_PROGRAM = "chrome"

_ENGINE = "engine"

_PATH_MAPPED = {"supports-path-mapping": "1"}

_LAUNCHER = """#!{bash}
# Chromium refuses to start as root with its sandbox, and test executors run as root.
[ "$EUID" != 0 ] || set -- --no-sandbox "$@"
exec "${{0%/*}}/{engine}/{program}" "$@"
"""

def _chromium_package_impl(ctx):
    package = ctx.actions.declare_directory(FOLDER)
    arguments = ctx.actions.args()
    arguments.add_all([ctx.file.archive, package], expand_directories = False)
    ctx.actions.run_shell(
        command = 'tar --extract --zstd --file "$1" --directory "$2" --strip-components 1',
        arguments = [arguments],
        inputs = [ctx.file.archive],
        outputs = [package],
        env = {"PATH": NIX["path"]},
        mnemonic = "ChromiumPackage",
        progress_message = "Unpacking %{input}",
        execution_requirements = _PATH_MAPPED,
    )
    return [DefaultInfo(files = depset([package]))]

chromium_package = rule(
    implementation = _chromium_package_impl,
    doc = """The released engine as `rikka-chromium/`. The tree is portable: it names no RUNPATH and the
    standard interpreter, and its action is path-mapped, so every configuration shares one copy.""",
    attrs = realising(REALISED.core) | {
        "archive": attr.label(allow_single_file = [".tar.zst"], mandatory = True),
    },
)

def _chromium_launcher_impl(ctx):
    engine = ctx.actions.declare_directory("{}/{}".format(ctx.label.name, _ENGINE))
    arguments = ctx.actions.args()
    arguments.add(ctx.file._session)
    arguments.add_all([NIX["patchelf"], NIX["chromium_interpreter"], NIX["chromium_runpath"]])
    arguments.add_all([ctx.file.engine, engine], expand_directories = False)
    ctx.actions.run(
        executable = NIX["bash"],
        arguments = [arguments],
        inputs = [ctx.file._session, ctx.file.engine],
        outputs = [engine],
        env = {"PATH": NIX["path"]},
        mnemonic = "ChromiumSession",
        progress_message = "Pointing %{label} at the store's libraries",
        execution_requirements = _PATH_MAPPED,
    )

    launcher = ctx.actions.declare_file("{}/{}".format(ctx.label.name, _PROGRAM))
    ctx.actions.write(
        output = launcher,
        content = _LAUNCHER.format(bash = NIX["bash"], engine = _ENGINE, program = _PROGRAM),
        is_executable = True,
    )
    return [DefaultInfo(
        files = depset([launcher, engine]),
        runfiles = ctx.runfiles(files = [launcher, engine]),
    )]

chromium_launcher = rule(
    implementation = _chromium_launcher_impl,
    doc = """`<name>/chrome`, which runs `<name>/engine`, a copy of the portable `engine` whose ELF files use
    the store's loader and libraries; development runs and tests name its folder `<name>` in
    `RIKKA_CHROMIUM_PATH`.""",
    exec_compatible_with = GRAPHICS,
    attrs = realising(REALISED.graphics) | {
        "engine": attr.label(allow_single_file = True, mandatory = True),
        "_session": attr.label(default = "//bazel/chromium:session.sh", allow_single_file = True),
    },
)
