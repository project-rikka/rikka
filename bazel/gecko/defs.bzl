"""Builds the Gecko engine from the pinned Firefox source and wraps it for development runs."""

load("@nix//:paths.bzl", "NIX")
load("//bazel/nix:defs.bzl", "REALISED", "realising")
load("//bazel/platforms:defs.bzl", "GECKO", "GRAPHICS")

PROGRAM = "rikka-gecko"

_ENGINE = "engine"

_PATH_MAPPED = {"supports-path-mapping": "1"}

_LAUNCHER = """#!{bash}
{environment}
exec "${{0%/*}}/{engine}/{program}" "$@"
"""

def _gecko_build_impl(ctx):
    package = ctx.actions.declare_directory(PROGRAM)
    arguments = ctx.actions.args()
    arguments.add("-I")
    arguments.add(ctx.file._driver)
    arguments.add("--source", ctx.file.source)
    arguments.add("--engine", ctx.label.package)
    arguments.add("--toolchain", NIX["gecko_toolchain"])
    arguments.add_all("--out", [package], expand_directories = False)
    ctx.actions.run(
        executable = NIX["gecko_python"],
        arguments = [arguments],
        inputs = [ctx.file._driver, ctx.file.source, ctx.file.mozconfig] + ctx.files.patches + ctx.files.project,
        outputs = [package],
        mnemonic = "GeckoBuild",
        progress_message = "Building Gecko from %{input}",
        execution_requirements = _PATH_MAPPED,
    )
    return [DefaultInfo(files = depset([package]))]

gecko_build = rule(
    implementation = _gecko_build_impl,
    doc = """Packages Gecko as `rikka-gecko/`: the Firefox source with this package's `patches/`, its `rikka/`
    project and `mozconfig`, built by `mach` on an executor that carries the Gecko toolchain. The tree is
    portable (no RUNPATH, the standard interpreter) and its action is path-mapped, so every configuration,
    the distribution's included, shares one build.""",
    exec_compatible_with = GECKO,
    attrs = realising(REALISED.gecko) | {
        "mozconfig": attr.label(allow_single_file = True, mandatory = True),
        "patches": attr.label_list(allow_files = [".patch"]),
        "project": attr.label_list(allow_files = True, mandatory = True),
        "source": attr.label(allow_single_file = [".tar.xz"], mandatory = True),
        "_driver": attr.label(default = "//bazel/gecko:build.py", allow_single_file = True),
    },
)

def _exports(kind, variables):
    if kind == "prefix":
        return ['export {name}="{value}${{{name}:+:${name}}}"'.format(name = name, value = value) for name, value in variables.items()]
    return ['export {name}="{value}"'.format(name = name, value = value) for name, value in variables.items()]

def _gecko_launcher_impl(ctx):
    engine = ctx.actions.declare_directory("{}/{}".format(ctx.label.name, _ENGINE))
    arguments = ctx.actions.args()
    arguments.add(ctx.file._session)
    arguments.add_all([NIX["patchelf"], NIX["gecko_interpreter"], NIX["gecko_runpath"]])
    arguments.add_all([ctx.file.engine, engine], expand_directories = False)
    ctx.actions.run(
        executable = NIX["bash"],
        arguments = [arguments],
        inputs = [ctx.file._session, ctx.file.engine],
        outputs = [engine],
        env = {"PATH": NIX["path"]},
        mnemonic = "GeckoSession",
        progress_message = "Pointing %{label} at the store's libraries",
        execution_requirements = _PATH_MAPPED,
    )

    environment = NIX["gecko_runtime_environment"]
    launcher = ctx.actions.declare_file("{}/{}".format(ctx.label.name, PROGRAM))
    ctx.actions.write(
        output = launcher,
        content = _LAUNCHER.format(
            bash = NIX["bash"],
            environment = "\n".join(_exports("prefix", environment["prefix"]) + _exports("set", environment["set"])),
            engine = _ENGINE,
            program = PROGRAM,
        ),
        is_executable = True,
    )
    return [DefaultInfo(
        files = depset([launcher, engine]),
        runfiles = ctx.runfiles(files = [launcher, engine]),
    )]

gecko_launcher = rule(
    implementation = _gecko_launcher_impl,
    doc = """`<name>/rikka-gecko`, which runs `<name>/engine`, a copy of the portable `engine` whose ELF files
    use the store's loader and libraries, with the GTK environment those libraries need; development runs
    and tests name its folder `<name>` in `RIKKA_GECKO_PATH`.""",
    exec_compatible_with = GRAPHICS,
    attrs = realising(REALISED.graphics) | {
        "engine": attr.label(allow_single_file = True, mandatory = True),
        "_session": attr.label(default = "//bazel/gecko:session.sh", allow_single_file = True),
    },
)
