"""Builds the Gecko engine from the pinned Firefox source and wraps it for development runs."""

load("@nix//:paths.bzl", "NIX")
load("//bazel/nix:defs.bzl", "REALISED", "realising")
load("//bazel/platforms:defs.bzl", "GECKO")

PROGRAM = "rikka-gecko"

_LAUNCHER = """#!{bash}
{environment}
exec "${{0%/*}}/{relative}/{program}" "$@"
"""

def _gecko_build_impl(ctx):
    package = ctx.actions.declare_directory(PROGRAM)
    arguments = ctx.actions.args()
    arguments.add("--source", ctx.file.source)
    arguments.add("--engine", ctx.label.package)
    arguments.add("--toolchain", NIX["gecko_toolchain"])
    arguments.add("--out", package.path)
    portable = ctx.attr._portable[platform_common.ConstraintValueInfo]
    arguments.add("--linkage", "portable" if ctx.target_platform_has_constraint(portable) else "session")
    ctx.actions.run(
        executable = ctx.executable._build,
        arguments = [arguments],
        inputs = [ctx.file.source, ctx.file.mozconfig] + ctx.files.patches + ctx.files.project,
        outputs = [package],
        mnemonic = "GeckoBuild",
        progress_message = "Building Gecko from %{input}",
    )
    return [DefaultInfo(files = depset([package]))]

gecko_build = rule(
    implementation = _gecko_build_impl,
    doc = """Packages Gecko as `rikka-gecko/`: the Firefox source with this package's `patches/`, its `rikka/`
    project and `mozconfig`, built by `mach` on an executor that carries the Gecko toolchain. Development builds
    carry the dev shell's RUNPATH; portable builds (the `linux_portable` platform) carry none and the standard
    interpreter, like `//bazel/config:linkage.bzl`.""",
    exec_compatible_with = GECKO,
    attrs = realising(REALISED.gecko) | {
        "mozconfig": attr.label(allow_single_file = True, mandatory = True),
        "patches": attr.label_list(allow_files = [".patch"]),
        "project": attr.label_list(allow_files = True, mandatory = True),
        "source": attr.label(allow_single_file = [".tar.xz"], mandatory = True),
        "_build": attr.label(
            default = "//crates/web/rikka-gecko-build",
            executable = True,
            cfg = "exec",
        ),
        "_portable": attr.label(default = "//bazel/platforms:portable"),
    },
)

def _exports(kind, variables):
    if kind == "prefix":
        return ['export {name}="{value}${{{name}:+:${name}}}"'.format(name = name, value = value) for name, value in variables.items()]
    return ['export {name}="{value}"'.format(name = name, value = value) for name, value in variables.items()]

def _gecko_launcher_impl(ctx):
    package = ctx.file.engine
    if package.short_path != "{}/{}".format(ctx.label.package, PROGRAM):
        fail("{} must be the {} folder of this package".format(ctx.attr.engine.label, PROGRAM))
    environment = NIX["gecko_runtime_environment"]
    launcher = ctx.actions.declare_file("{}/{}".format(ctx.label.name, PROGRAM))
    ctx.actions.write(
        output = launcher,
        content = _LAUNCHER.format(
            bash = NIX["bash"],
            environment = "\n".join(_exports("prefix", environment["prefix"]) + _exports("set", environment["set"])),
            relative = "../" + package.basename,
            program = PROGRAM,
        ),
        is_executable = True,
    )
    return [DefaultInfo(
        files = depset([launcher]),
        runfiles = ctx.runfiles(files = [launcher, package]),
    )]

gecko_launcher = rule(
    implementation = _gecko_launcher_impl,
    doc = """`<name>/rikka-gecko`, which runs `engine` with the GTK environment the development shell's
    libraries need; development runs and tests name its folder `<name>` in `RIKKA_GECKO_PATH`.""",
    attrs = realising(REALISED.graphics) | {
        "engine": attr.label(allow_single_file = True, mandatory = True),
    },
)
