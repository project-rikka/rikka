"""Execution constraints of targets whose actions need the website, graphics, Gecko or cross toolchains."""

WEBSITE = ["//bazel/platforms:with_website"]

GRAPHICS = ["//bazel/platforms:with_graphics"]

GECKO = ["//bazel/platforms:with_gecko"]

CROSS = ["//bazel/platforms:with_cross"]
