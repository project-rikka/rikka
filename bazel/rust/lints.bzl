"""The clippy and rustfmt checks of a Rust target, as output groups of the target that holds it."""

load("@rules_rust//rust:defs.bzl", "rust_clippy_aspect", "rustfmt_aspect")

LINT_ASPECTS = [rust_clippy_aspect, rustfmt_aspect]

_LINT_GROUPS = ["clippy_checks", "clippy_output", "rustfmt_checks"]

def lint_groups(target):
    """The lint output groups the aspects put on `target`.

    Args:
        target: a target reached through an attribute that applies `LINT_ASPECTS`.

    Returns:
        A dict of output group names to their files.
    """
    groups = target[OutputGroupInfo] if OutputGroupInfo in target else None
    return {group: getattr(groups, group) for group in _LINT_GROUPS if groups and hasattr(groups, group)}

def _program_lints_impl(ctx):
    return [OutputGroupInfo(**lint_groups(ctx.attr.program))]

program_lints = rule(
    implementation = _program_lints_impl,
    doc = """The lints of a program, which `--config=check` builds instead of linking the program.""",
    attrs = {
        "program": attr.label(aspects = LINT_ASPECTS, mandatory = True),
    },
)
