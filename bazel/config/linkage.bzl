"""How linked programs find their libraries.

Development builds carry the flake's session RUNPATH. Portable builds (`--config=dist`, the `linux_portable` platform) carry no
RUNPATH and the standard interpreter, so the distribution's package relinks them against nixpkgs.
"""

load("@nix//:paths.bzl", "NIX")

_INTERPRETER = "/lib64/ld-linux-x86-64.so.2"

_LINK_ARG = "-Clink-arg="

LINKAGE = select({
    Label("//bazel/platforms:portable"): [_LINK_ARG + "-Wl,--dynamic-linker=" + _INTERPRETER],
    Label("@platforms//os:windows"): [],
    "//conditions:default": [_LINK_ARG + "-Wl,-rpath," + NIX["runpath"]],
})
