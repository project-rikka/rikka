"""Execution constraints of targets whose actions need the language, graphics, Gecko or cross toolchains."""

LANGUAGES = ["//bazel/platforms:with_languages"]

GRAPHICS = ["//bazel/platforms:with_graphics"]

GECKO = ["//bazel/platforms:with_gecko"]

CROSS = ["//bazel/platforms:with_cross"]
