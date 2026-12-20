"""SDK bindings generated from `//sdk:rikka.ridl` by `rikka-sdk-codegen`."""

load("@bazel_skylib//rules:diff_test.bzl", "diff_test")
load("@bazel_skylib//rules:run_binary.bzl", "run_binary")

_IDL = "//sdk:rikka.ridl"

_CODEGEN = "//sdk/codegen:rikka-sdk-codegen"

GENERATED = "generated/"

def _bundle(name, outs, prefix):
    """Concatenates `outs`, each under a header naming it, so one diff covers them all."""
    native.genrule(
        name = name,
        srcs = [prefix + out for out in outs],
        outs = [name + ".txt"],
        cmd = "{ %s; } > $@" % "; ".join([
            'echo "== %s"; cat $(location %s)' % (out, prefix + out)
            for out in outs
        ]),
        target_compatible_with = ["@platforms//os:linux"],
    )

def rikka_bindings(name, language, outs, committed = True, visibility = None):
    """Generates one language's bindings into this package.

    Committed bindings are written to `generated/<out>` and checked against the copies committed
    at `<out>` by one test, which `bazel run //xtask -- sdk` refreshes. Build-time bindings are
    written to `<out>`.

    Args:
        name: target name of the generated files.
        language: the codegen language, such as `c`, `cpp` or `rust`.
        outs: every file the language produces, relative to this package.
        committed: whether the files are committed to the source tree.
        visibility: visibility of the generated files.
    """
    generated = [GENERATED + out for out in outs] if committed else outs
    run_binary(
        name = name,
        srcs = [_IDL],
        outs = generated,
        args = ["$(execpath %s)" % _IDL, language] + ["$(execpath %s)" % out for out in generated],
        tool = _CODEGEN,
        visibility = visibility,
    )
    if not committed:
        return
    _bundle(name + "_generated_files", outs, GENERATED)
    _bundle(name + "_committed_files", outs, "")
    diff_test(
        name = name + "_is_current",
        file1 = name + "_generated_files",
        file2 = name + "_committed_files",
        failure_message = "%s has stale %s bindings; regenerate them with `bazel run //xtask -- sdk`" % (native.package_name(), language),
        target_compatible_with = ["@platforms//os:linux"],
    )
