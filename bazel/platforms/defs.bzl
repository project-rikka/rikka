"""Execution constraints of targets whose actions need the language, Gecko or cross toolchains."""

LANGUAGES = ["//bazel/platforms:with_languages"]

GECKO = ["//bazel/platforms:with_gecko"]

CROSS = ["//bazel/platforms:with_cross"]
