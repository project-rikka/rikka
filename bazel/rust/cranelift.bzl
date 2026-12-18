"""The Cranelift backend of development builds, and the check that it left no trap behind.

Cranelift replaces an LLVM intrinsic it cannot lower, such as a VAES or AVX-512 one that a
dependency's generic code reaches through runtime feature detection, with a call that aborts with
a message naming the intrinsic and linking cg_clif's tracking issue. The `cranelift_traps` aspect
(`--config=lint`) fails on any Cranelift-compiled library, binary or shared library whose output
holds that message, so such a crate has to use LLVM instead.
"""

load("@nix//:paths.bzl", "NIX")

CRANELIFT = "-Zcodegen-backend=cranelift"

_TRAP = "rustc_codegen_cranelift/issues/171"

_INTRINSIC = "llvm\\.[A-Za-z0-9_.]+ is not yet supported"

_RULES = ["rust_binary", "rust_library", "rust_shared_library"]

_SCAN = """
stamp=$1
label=$2
shift 2
if grep -qF '{trap}' "$@"; then
    echo "error: $label: Cranelift turned these intrinsics into aborting traps; build it with cranelift = False:" >&2
    grep -ahoE '{intrinsic}' "$@" | sort -u >&2
    exit 1
fi
: > "$stamp"
"""

def _cranelift_traps_impl(target, ctx):
    if ctx.rule.kind not in _RULES or CRANELIFT not in ctx.rule.attr.rustc_flags:
        return []
    outputs = target[DefaultInfo].files
    stamp = ctx.actions.declare_file(ctx.label.name + ".cranelift_traps.ok")
    arguments = ctx.actions.args()
    arguments.add_all(["-c", _SCAN.format(trap = _TRAP, intrinsic = _INTRINSIC), "cranelift_traps", stamp, "//{}:{}".format(ctx.label.package, ctx.label.name)])
    arguments.add_all(outputs)
    ctx.actions.run(
        executable = NIX["bash"],
        arguments = [arguments],
        inputs = outputs,
        outputs = [stamp],
        env = {"PATH": NIX["path"]},
        mnemonic = "CraneliftTraps",
        progress_message = "Checking %{label} for Cranelift traps",
    )
    return [OutputGroupInfo(cranelift_traps = depset([stamp]))]

cranelift_traps = aspect(
    implementation = _cranelift_traps_impl,
    doc = "Fails when Cranelift replaced an unsupported intrinsic of a crate with a trap.",
)
