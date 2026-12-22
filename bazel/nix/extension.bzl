"""Exposes the flake's Nix toolchains to Bazel.

`@nix` names every toolchain store path, found by evaluating the flake's `bazel.description`;
evaluation downloads nothing. On a BuildBuddy runner `tools/bazel` evaluates it once per state of
the flake's files and names the result in `RIKKA_NIX_DESCRIPTION`, which `@nix` reads instead.
A remote executor carries those paths in its image. When this machine runs a bundle's tools itself
(`--config=realise`, which sets `RIKKA_NIX_REALISE`), the repository `@nix_<bundle>` builds or
substitutes the bundle the first time a target needs it.
"""

_REALISE = "RIKKA_NIX_REALISE"

# A file holding `bazel.description` for the flake's current files, `bundles.host` already built.
_DESCRIPTION = "RIKKA_NIX_DESCRIPTION"

_BUNDLES = ["core", "cross", "website", "graphics", "gecko"]

_FLAKE_FILES = [
    "flake.nix",
    "flake.lock",
    "rust-toolchain.toml",
    "third_party/rust/Cargo.lock",
    "website/package.json",
    "website/package-lock.json",
]

_FLAKE_TREES = ["nix"]

_COMPILERS = ["rustc", "rustdoc", "clippy-driver"]

_TOOLS = ["cargo", "rustfmt"]

_WRAPPER = """#!{bash}
exec {target} "$@"
"""

_COMPILER_WRAPPER = """#!{bash}
arguments=({sysroot})
skip=
for argument in "$@"; do
    if [ -n "$skip" ]; then
        skip=
        continue
    fi
    case $argument in
        --sysroot) skip=1 ;;
        --sysroot=*) ;;
        *) arguments+=("$argument") ;;
    esac
done
exec {target} "${{arguments[@]}}"
"""

_REALISED_BUILD = """filegroup(
    name = "realised",
    visibility = ["//visibility:public"],
)
"""

def _flake(rctx):
    workspace = rctx.path(Label("//:MODULE.bazel")).dirname
    for name in _FLAKE_FILES:
        rctx.watch(workspace.get_child(name))
    for name in _FLAKE_TREES:
        rctx.watch_tree(workspace.get_child(name))
    return str(workspace)

def _nix(rctx, arguments):
    program = rctx.which("nix")
    if not program:
        fail("nix is not on PATH; Bazel takes Rikka's toolchains from the flake")
    rctx.report_progress("nix " + " ".join(arguments))
    result = rctx.execute(
        [program, "--extra-experimental-features", "nix-command flakes"] + arguments,
        timeout = 7200,
    )
    if result.return_code != 0:
        fail("nix {} failed:\n{}".format(" ".join(arguments), result.stderr))
    return result.stdout

def _build(rctx, flake, attribute):
    return _nix(rctx, ["build", "--no-link", "--print-out-paths", "{}#bazel.{}".format(flake, attribute)]).strip()

def _wrap(rctx, template, bash, name, target, sysroot = ""):
    rctx.file(name, template.format(bash = bash, target = target, sysroot = sysroot), executable = True)

def _description(rctx):
    flake = _flake(rctx)
    evaluated = rctx.getenv(_DESCRIPTION)
    if evaluated:
        return json.decode(rctx.read(evaluated, watch = "no"))
    description = json.decode(_nix(rctx, ["eval", "--json", flake + "#bazel.description"]))
    _build(rctx, flake, "bundles.host")
    return description

def _nix_repository_impl(rctx):
    nix = _description(rctx)
    bash = nix["bash"]

    for tool in _COMPILERS:
        target = "{}/bin/{}".format(nix["rust"], tool)
        _wrap(rctx, _COMPILER_WRAPPER, bash, "rust/bin/" + tool, target)
        _wrap(rctx, _COMPILER_WRAPPER, bash, "rust_cross/bin/" + tool, target, "--sysroot=" + nix["rust_cross"])
    for tool in _TOOLS:
        _wrap(rctx, _WRAPPER, bash, "rust/bin/" + tool, "{}/bin/{}".format(nix["rust"], tool))
    rctx.file("rust/host_tools", "")

    rctx.file("paths.bzl", "NIX = {}\n".format(json.encode_indent(nix, indent = "    ")))
    rctx.template(
        "BUILD.bazel",
        Label("//bazel/nix:BUILD.nix.bazel"),
        substitutions = {"{toolchains}": str(Label("//bazel/nix:toolchains.bzl"))},
    )

nix_repository = repository_rule(implementation = _nix_repository_impl)

def _nix_bundle_impl(rctx):
    if rctx.getenv(_REALISE) == "1":
        _build(rctx, _flake(rctx), "bundles." + rctx.attr.bundle)
    rctx.file("BUILD.bazel", _REALISED_BUILD)

nix_bundle = repository_rule(
    implementation = _nix_bundle_impl,
    attrs = {"bundle": attr.string(mandatory = True, values = _BUNDLES)},
)

def _nix_hrtf_impl(rctx):
    rctx.symlink(_build(rctx, _flake(rctx), "shipped.hrtf"), "hrtf")
    rctx.file("BUILD.bazel", """package(default_visibility = ["//visibility:public"])

exports_files(glob(["hrtf/*"]))

filegroup(
    name = "hrtf",
    srcs = glob(["hrtf/*"]),
)
""")

nix_hrtf = repository_rule(implementation = _nix_hrtf_impl)

def _nix_impl(mctx):
    nix_repository(name = "nix")
    for bundle in _BUNDLES:
        nix_bundle(name = "nix_" + bundle, bundle = bundle)
    nix_hrtf(name = "nix_hrtf")
    return mctx.extension_metadata(
        root_module_direct_deps = ["nix", "nix_hrtf"] + ["nix_" + bundle for bundle in _BUNDLES],
        root_module_direct_dev_deps = [],
        reproducible = True,
    )

nix = module_extension(implementation = _nix_impl)
