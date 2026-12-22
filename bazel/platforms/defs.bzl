"""Execution constraints of targets whose actions need the website, graphics or cross toolchains."""

WEBSITE = ["//bazel/platforms:with_website"]

GRAPHICS = ["//bazel/platforms:with_graphics"]

CROSS = ["//bazel/platforms:with_cross"]
