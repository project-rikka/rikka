"""Windows executables and the portable Windows distribution."""

load("@bazel_skylib//lib:paths.bzl", "paths")
load("@nix//:paths.bzl", "NIX")
load("//bazel/nix:defs.bzl", "REALISED", "realising")
load("//bazel/notices:defs.bzl", "NoticesInfo")
load("//bazel/platforms:defs.bzl", "CROSS")
load("//bazel/rust:defs.bzl", "rikka_binary")
load("//bazel/version:defs.bzl", "VERSION_ATTRS", "release_version")

_WINDOWS = "@platforms//os:windows"

_WINDOWS_PLATFORM = Label("//bazel/platforms:windows")

_PRODUCT = "Rikka"

_DEVELOPMENT_VERSION = "0.0.0"

def _version_numbers(version):
    numbers = version.split(".")
    if not all([int(number) <= 65535 for number in numbers]):
        fail("version {} has a part above 65535, which Windows cannot record".format(version))
    return numbers + ["0"]

def _rc_string(text):
    return text.replace("\"", "\"\"")

def _xml_text(text):
    return text.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")

def _windows_resource_impl(ctx):
    version = release_version(ctx) or _DEVELOPMENT_VERSION
    numbers = _version_numbers(version)
    description = "{} {}".format(_PRODUCT, ctx.attr.product)
    manifest = ctx.actions.declare_file(ctx.attr.file_name + ".manifest")
    ctx.actions.expand_template(
        template = ctx.file._manifest,
        output = manifest,
        substitutions = {
            "@DESCRIPTION@": _xml_text(description),
            "@IDENTITY@": "{}.{}".format(_PRODUCT, ctx.attr.product.replace(" ", "")),
            "@VERSION@": ".".join(numbers),
        },
    )

    script = ctx.actions.declare_file(ctx.attr.file_name + ".rc")
    ctx.actions.expand_template(
        template = ctx.file._script,
        output = script,
        substitutions = {
            "@DESCRIPTION@": _rc_string(description),
            "@FILE_NAME@": _rc_string(ctx.attr.file_name),
            "@INTERNAL_NAME@": _rc_string(paths.split_extension(ctx.attr.file_name)[0]),
            "@VERSION@": version,
            "@VERSION_COMMAS@": ",".join(numbers),
        },
    )

    resource = ctx.actions.declare_file(ctx.attr.file_name + ".res.o")
    ctx.actions.run(
        executable = NIX["windows"]["windres"],
        arguments = [
            "--input-format=rc",
            "--output-format=coff",
            "--include-dir=" + paths.dirname(script.path),
            "--input=" + script.path,
            "--output=" + resource.path,
        ],
        inputs = [script, manifest],
        outputs = [resource],
        env = {"PATH": NIX["path"]},
        mnemonic = "WindowsResource",
        progress_message = "Compiling the Windows resources of %{label}",
    )
    return [DefaultInfo(files = depset([resource]))]

windows_resource = rule(
    implementation = _windows_resource_impl,
    exec_compatible_with = CROSS,
    doc = "A COFF object holding an executable's manifest and version information.",
    attrs = VERSION_ATTRS | realising(REALISED.cross) | {
        "file_name": attr.string(mandatory = True, doc = "the built file's name, such as `rikka-paint.exe`"),
        "product": attr.string(mandatory = True, doc = "the product's name after `Rikka`"),
        "_manifest": attr.label(
            default = Label("//bazel/windows:application.manifest.in"),
            allow_single_file = True,
        ),
        "_script": attr.label(
            default = Label("//bazel/windows:resource.rc.in"),
            allow_single_file = True,
        ),
    },
)

def _linked_resource(name, product, kwargs):
    resource = name + "_windows_resource"
    windows_resource(
        name = resource,
        file_name = name + ".exe",
        product = product,
        target_compatible_with = [_WINDOWS],
        visibility = ["//visibility:private"],
    )
    return kwargs | {
        "compile_data": kwargs.pop("compile_data", []) + select({
            _WINDOWS: [":" + resource],
            "//conditions:default": [],
        }),
        "rustc_flags": kwargs.pop("rustc_flags", []) + select({
            _WINDOWS: ["-Clink-arg=$(location :{})".format(resource)],
            "//conditions:default": [],
        }),
    }

def rikka_application(name, product, **kwargs):
    """A desktop application's executable; on Windows it carries a manifest and version.

    It also declares `<name>_windows_zip`, the application's portable Windows ZIP.

    Args:
        name: target name and the built executable's file name.
        product: the application's name after `Rikka`, such as `Paint`.
        **kwargs: passed to `rikka_binary`.
    """
    rikka_binary(name = name, **_linked_resource(name, product, kwargs))
    windows_zip(
        name = name + "_windows_zip",
        out = name + "-windows-x86_64.zip",
        program = ":" + name,
        tags = ["manual"],
    )

WindowsRuntimeInfo = provider(
    doc = "Parts of the Windows runtime that a library loads or embeds.",
    fields = {
        "libraries": "depset of DLL paths, placed beside the binary that loads them",
        "files": "depset of `FILE=ENTRY` placements",
        "trees": "depset of `DIRECTORY=ENTRY` placements",
        "inputs": "depset of build files that placements read",
    },
)

def _windows_runtime_impl(ctx):
    runtime = NIX["windows_runtime"]
    libraries = ["{}/bin/{}".format(runtime, library) for library in ctx.attr.libraries]
    files = [
        "{}/{}={}".format(NIX["icon_fonts"], name, entry)
        for name, entry in ctx.attr.icon_font_licenses.items()
    ]
    trees = ["{}/share/licenses/{}=licenses/{}".format(runtime, name, name) for name in ctx.attr.licenses]
    inputs = []
    for target, folder in ctx.attr.assets.items():
        for file in target.files.to_list():
            inputs.append(file)
            files.append("{}={}/{}".format(file.path, folder, file.basename))
    return [WindowsRuntimeInfo(
        libraries = depset(libraries),
        files = depset(files),
        trees = depset(trees),
        inputs = depset(inputs),
    )]

windows_runtime = rule(
    implementation = _windows_runtime_impl,
    doc = """What a library needs beside the program on Windows, from `NIX["windows_runtime"]`.

    A library lists it in its `data`; every Windows ZIP that reaches the library ships these DLLs
    beside the binary that reaches it, and their licences.
    """,
    attrs = {
        "assets": attr.label_keyed_string_dict(
            allow_files = True,
            doc = "build files placed under their own names in the folder each maps to",
        ),
        "icon_font_licenses": attr.string_dict(doc = "licence files of the icon fonts and their entries"),
        "libraries": attr.string_list(doc = "DLLs in the runtime's `bin`, placed beside the binary"),
        "licenses": attr.string_list(doc = "folders in the runtime's `share/licenses`, placed in `licenses/`"),
    },
)

_ShippedInfo = provider(
    doc = "The Windows runtime parts a target and its dependencies need.",
    fields = {
        "libraries": "depset of DLL paths",
        "files": "depset of `FILE=ENTRY` placements",
        "trees": "depset of `DIRECTORY=ENTRY` placements",
        "inputs": "depset of build files that placements read",
    },
)

_SHIPPED_ATTRIBUTES = ["deps", "data"]

def _shipped_impl(target, ctx):
    libraries = []
    files = []
    trees = []
    inputs = []
    if WindowsRuntimeInfo in target:
        libraries.append(target[WindowsRuntimeInfo].libraries)
        files.append(target[WindowsRuntimeInfo].files)
        trees.append(target[WindowsRuntimeInfo].trees)
        inputs.append(target[WindowsRuntimeInfo].inputs)
    for attribute in _SHIPPED_ATTRIBUTES:
        dependencies = getattr(ctx.rule.attr, attribute, [])
        if type(dependencies) != "list":
            continue
        for dependency in dependencies:
            if _ShippedInfo in dependency:
                libraries.append(dependency[_ShippedInfo].libraries)
                files.append(dependency[_ShippedInfo].files)
                trees.append(dependency[_ShippedInfo].trees)
                inputs.append(dependency[_ShippedInfo].inputs)
    return [_ShippedInfo(
        libraries = depset(transitive = libraries),
        files = depset(transitive = files),
        trees = depset(transitive = trees),
        inputs = depset(transitive = inputs),
    )]

_shipped = aspect(
    implementation = _shipped_impl,
    attr_aspects = _SHIPPED_ATTRIBUTES,
)

def _to_windows_impl(_settings, _attr):
    return {"//command_line_option:platforms": [str(_WINDOWS_PLATFORM)]}

_to_windows = transition(
    implementation = _to_windows_impl,
    inputs = [],
    outputs = ["//command_line_option:platforms"],
)

def _windows_zip_impl(ctx):
    executable = ctx.attr.program[DefaultInfo].files_to_run.executable
    shipped = ctx.attr.program[_ShippedInfo]
    args = ctx.actions.args()
    args.add("--objdump", NIX["windows"]["objdump"])
    args.add("--output", ctx.outputs.out)
    args.add("--program", "{}={}".format(executable.path, executable.basename))
    inputs = [executable]

    runtime = {paths.basename(library): library for library in shipped.libraries.to_list()}
    for placement in shipped.files.to_list():
        source, _, entry = placement.partition("=")
        runtime[entry] = source
    for entry, source in sorted(runtime.items()):
        args.add("--file", "{}={}".format(source, entry))
    args.add_all(sorted(shipped.trees.to_list()), before_each = "--tree")

    for placement in ctx.attr._notices[NoticesInfo].placements:
        inputs.append(placement.file)
        args.add("--file", "{}={}".format(placement.file.path, placement.entry))

    ctx.actions.run(
        executable = ctx.executable._package,
        arguments = [args],
        inputs = depset(inputs, transitive = [shipped.inputs]),
        outputs = [ctx.outputs.out],
        mnemonic = "WindowsZip",
        progress_message = "Packing %{output}",
    )
    return [DefaultInfo(files = depset([ctx.outputs.out]))]

windows_zip = rule(
    implementation = _windows_zip_impl,
    cfg = _to_windows,
    exec_compatible_with = CROSS,
    doc = """A portable Windows distribution as a deterministic ZIP, built for Windows from any platform.

    The program sits at the archive root with the DLLs it loads beside it and the licences in
    `licenses/`; fonts are compiled into the program. Packing fails when a binary imports a library
    that neither Windows nor its folder provides.
    """,
    attrs = realising(REALISED.cross) | {
        "out": attr.output(mandatory = True),
        "program": attr.label(
            aspects = [_shipped],
            mandatory = True,
            doc = "the executable placed at the archive root",
        ),
        "_notices": attr.label(default = Label("//bazel/notices:rikka"), providers = [NoticesInfo]),
        "_package": attr.label(
            default = Label("//xtask/package"),
            executable = True,
            cfg = "exec",
        ),
    },
)
