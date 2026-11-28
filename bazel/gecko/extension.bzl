"""Fetches the Firefox source release that `engine/gecko/upstream.json` pins."""

load("@bazel_tools//tools/build_defs/repo:http.bzl", "http_file")

def _firefox_impl(mctx):
    pins = [tag.file for module in mctx.modules for tag in module.tags.pin]
    if len(pins) != 1:
        fail("expected one firefox.pin tag, found {}".format(len(pins)))
    source = json.decode(mctx.read(pins[0]))["source"]
    http_file(
        name = "firefox_source",
        urls = [source["url"]],
        sha256 = source["sha256"],
        downloaded_file_path = source["url"].rpartition("/")[2],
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
