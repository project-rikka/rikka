"""Fetches the Firefox source release that `engine/gecko/upstream.json` pins."""

load("@bazel_tools//tools/build_defs/repo:http.bzl", "http_file")

_SOURCE = "https://archive.mozilla.org/pub/firefox/releases/{version}/source/firefox-{version}.source.tar.xz"

def _firefox_impl(mctx):
    pins = [tag.file for module in mctx.modules for tag in module.tags.pin]
    if len(pins) != 1:
        fail("expected one firefox.pin tag, found {}".format(len(pins)))
    pin = json.decode(mctx.read(pins[0]))
    http_file(
        name = "firefox_source",
        urls = [_SOURCE.format(version = pin["version"])],
        sha256 = pin["sha256"],
        downloaded_file_path = "firefox-{}.source.tar.xz".format(pin["version"]),
    )
    return mctx.extension_metadata(
        root_module_direct_deps = ["firefox_source"],
        root_module_direct_dev_deps = [],
        reproducible = True,
    )

firefox = module_extension(
    implementation = _firefox_impl,
    tag_classes = {"pin": tag_class(attrs = {"file": attr.label(mandatory = True)})},
)
