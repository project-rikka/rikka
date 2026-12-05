"""Rikka's one version: `xtask` sets it for releases, and development builds leave it empty."""

load("@bazel_skylib//rules:common_settings.bzl", "BuildSettingInfo")

VERSION_ATTRS = {
    "_version": attr.label(default = Label("//bazel/version:version")),
}

def release_version(ctx):
    """The release version a rule with `VERSION_ATTRS` builds, or "" in a development build.

    Args:
        ctx: the rule context.

    Returns:
        `MAJOR.MINOR.PATCH`, or "" when no release version is set.
    """
    version = ctx.attr._version[BuildSettingInfo].value
    if version and (len(version.split(".")) != 3 or not all([part.isdigit() for part in version.split(".")])):
        fail("--//bazel/version:version={} is not MAJOR.MINOR.PATCH".format(version))
    return version

def _rustc_version_env_impl(ctx):
    environment = ctx.actions.declare_file(ctx.label.name + ".env")
    ctx.actions.write(environment, "RIKKA_VERSION={}\n".format(release_version(ctx)))
    return [DefaultInfo(files = depset([environment]))]

rustc_version_env = rule(
    implementation = _rustc_version_env_impl,
    doc = "A `rustc_env_files` entry setting `RIKKA_VERSION` to the release version, empty in development builds.",
    attrs = VERSION_ATTRS,
)
