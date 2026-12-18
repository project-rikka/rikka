"""Rikka's C and C++ rules: programs over the SDK linked with the session's RUNPATH."""

load("@nix//:paths.bzl", "NIX")
load("@rules_cc//cc:cc_binary.bzl", "cc_binary")
load("//bazel/config:linkage.bzl", "linkage")
load("//bazel/shipped:defs.bzl", "SHIPPED_ENV")
load("//bazel/test:defs.bzl", "hermetic_test")

_LINUX = ["@platforms//os:linux"]

_INTERFACE = """set -euo pipefail
export PATH="{path}"
"{nm}" --dynamic --defined-only --format=posix "{library}" | LC_ALL=C sort | while read -r symbol kind _; do
    case "$kind" in
    T) echo "void $symbol(void) {{}}" ;;
    *) echo "{library} exports $symbol of kind $kind, which an interface library cannot stand in for" >&2; exit 1 ;;
    esac
done | "{cc}" -x c -shared -fPIC -nostdlib -s -Wl,-soname,{soname} -Wl,--build-id=none -o "{output}" -
"""

def _interface_library_impl(ctx):
    library = ctx.file.library
    output = ctx.actions.declare_file(ctx.attr.soname.partition(".so")[0] + "-interface.so")
    ctx.actions.run(
        executable = NIX["bash"],
        inputs = [library],
        outputs = [output],
        arguments = ["-c", _INTERFACE.format(
            path = NIX["path"],
            nm = NIX["gnu"]["nm"],
            cc = NIX["gnu"]["cc"],
            library = library.path,
            soname = ctx.attr.soname,
            output = output.path,
        )],
        mnemonic = "InterfaceLibrary",
        progress_message = "Writing the interface library of %{label}",
        use_default_shell_env = False,
    )
    return [DefaultInfo(files = depset([output]))]

rikka_interface_library = rule(
    implementation = _interface_library_impl,
    doc = """A stub of a shared library that exports its functions under its SONAME and nothing else.

    Programs link against the stub and load the real library at run time, so they relink only when
    the exported functions change, not whenever the library's code does.
    """,
    attrs = {
        "library": attr.label(allow_single_file = True, mandatory = True, doc = "The shared library."),
        "soname": attr.string(mandatory = True, doc = "The library's `DT_SONAME`, such as `librikka.so.0`."),
    },
)

def rikka_cc_binary(name, **kwargs):
    """A C or C++ executable for Linux linked with the session's RUNPATH.

    Args:
        name: target name and the built executable's file name.
        **kwargs: passed to `cc_binary`.
    """
    env = SHIPPED_ENV | kwargs.pop("env", {})
    cc_binary(
        name = name,
        env = env,
        linkopts = kwargs.pop("linkopts", []) + linkage(executable = True),
        target_compatible_with = _LINUX,
        **kwargs
    )

def rikka_cc_test(name, timeout = "short", **kwargs):
    """A C or C++ test program, run hermetically as one process within Bazel's short timeout.

    `<name>` is the hermetic launcher of the `<name>_bin` program.

    Args:
        name: target name.
        timeout: Bazel's timeout for the program.
        **kwargs: passed to `cc_binary`.
    """
    tags = kwargs.pop("tags", [])
    cc_binary(
        name = name + "_bin",
        linkopts = kwargs.pop("linkopts", []) + linkage(executable = True),
        tags = tags,
        target_compatible_with = _LINUX,
        testonly = True,
        **kwargs
    )
    hermetic_test(
        name = name,
        binary = ":" + name + "_bin",
        tags = tags,
        timeout = timeout,
    )
