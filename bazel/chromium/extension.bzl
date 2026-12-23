"""Fetches the release of project-rikka/rikka-chromium that `engine/chromium/upstream.json` pins."""

load("@bazel_tools//tools/build_defs/repo:http.bzl", "http_file")

def _chromium_impl(mctx):
    pins = [tag.file for module in mctx.modules for tag in module.tags.pin]
    if len(pins) != 1:
        fail("expected one chromium.pin tag, found {}".format(len(pins)))
    pinned = json.decode(mctx.read(pins[0]))
    http_file(
        name = "rikka_chromium",
        urls = [pinned["url"]],
        sha256 = pinned["sha256"],
        downloaded_file_path = pinned["url"].rpartition("/")[2],
    )
    return mctx.extension_metadata(
        root_module_direct_deps = ["rikka_chromium"],
        root_module_direct_dev_deps = [],
        reproducible = True,
    )

chromium = module_extension(
    implementation = _chromium_impl,
    tag_classes = {"pin": tag_class(attrs = {"file": attr.label(mandatory = True)})},
)
