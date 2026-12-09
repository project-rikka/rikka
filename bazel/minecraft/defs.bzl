"""Rikka's Fabric rules: mods compiled against the pinned Minecraft client, the client run with them, and its sources."""

load("@minecraft//:versions.bzl", "FABRIC_LOADER", "MINECRAFT")
load("@nix//:paths.bzl", "NIX")
load("//bazel/java:defs.bzl", "RikkaJavaInfo")
load("//bazel/nix:defs.bzl", "REALISED", "realising")
load("//bazel/platforms:defs.bzl", "LANGUAGES")
load("//bazel/shipped:defs.bzl", "SHIPPED_ENV")
load("//bazel/version:defs.bzl", "VERSION_ATTRS", "release_version")

FabricModInfo = provider(
    doc = "A Fabric mod jar.",
    fields = {
        "jar": "the mod's jar",
        "libraries": "depset of shared libraries the mod loads",
    },
)

_MOD_METADATA = "fabric.mod.json"

_DEVELOPMENT_VERSION = "0.0.0+development"

_CLIENT_RECORD = "client.json"

_CLIENT_JAR = "rikka-client.jar"

_CLIENT_LIBRARIES = "natives/lib"

_MAPPING_NAMESPACE = "official"

_MIXIN_REMAP_TYPE = "static"

_JAR_DATE = "1980-01-01T00:00:02Z"

_DIGEST_SUFFIX = ".sha256"

_DIGEST = """set -eu
export PATH="$1"
sha256sum "$2" | cut -c1-64 > "$3"
"""

_NATIVES_PLACEHOLDER = "${natives_directory}"

_LAUNCHER_PLACEHOLDERS = {
    "${launcher_name}": "rikka",
    "${launcher_version}": "dev",
}

_RUN_DIRECTORY = "run"

_RUN_SCOPE_WORKTREE = "worktree"

_RUN_SCOPE_MAIN_CHECKOUT = "main_checkout"

_ASSETS_DIRECTORY = ".bazel/minecraft/assets"

_SOURCES_DIRECTORY = "mcsrc"

_SOURCES_CACHE = "rikka/minecraft/sources"

_SOURCES_RETENTION_DAYS = 30

_JAVAC_FLAGS = "-encoding UTF-8 -g -proc:none -implicit:none -Xlint:all,-classfile -Werror"

_COMPILE = """set -eu
export PATH="{path}"
classes="$(mktemp -d)"
trap 'rm -rf "$classes"' EXIT
"{java_home}/bin/javac" --release {release} {flags} -d "$classes" -classpath "{classpath}" {sources}
bundled=({bundled})
for library in "${{bundled[@]}}"; do
    (cd "$classes" && "{java_home}/bin/jar" --extract --file "$OLDPWD/$library")
done
rm -rf "$classes/module-info.class" "$classes/META-INF"
while [ "$#" -gt 0 ]; do
    mkdir -p "$classes/$(dirname "$2")"
    cp "$1" "$classes/$2"
    shift 2
done
"{java_home}/bin/jar" --create --file "{output}" --manifest "{manifest}" --date={date} -C "$classes" .
"""

_MANIFEST = """Manifest-Version: 1.0
Fabric-Mapping-Namespace: {namespace}
Fabric-Minecraft-Version: {minecraft}
Fabric-Loader-Version: {loader}
Fabric-Mixin-Group: {mixin_group}
Fabric-Mixin-Version: {mixin_version}
"""

def _game_attrs():
    return realising(REALISED.languages) | {
        "_client": attr.label(default = "@minecraft//:client", allow_files = True),
        "_libraries": attr.label(default = "@minecraft//:libraries", allow_files = True),
        "_fabric_loader": attr.label(default = "@minecraft//:fabric_loader", allow_files = True),
        "_fabric_loader_development": attr.label(
            default = "@minecraft//:fabric_loader_development",
            allow_files = True,
        ),
    }

def _game_jars(ctx):
    return ctx.files._libraries + ctx.files._fabric_loader + ctx.files._fabric_loader_development + ctx.files._client

def _resource_path(ctx, resource):
    prefix = "/".join([part for part in [ctx.label.package, ctx.attr.resource_strip_prefix] if part]) + "/"
    if not resource.short_path.startswith(prefix):
        fail("{} is outside {}".format(resource.short_path, prefix))
    return resource.short_path[len(prefix):]

def _fabric_mod_impl(ctx):
    resources = []
    for resource in ctx.files.resources:
        path = _resource_path(ctx, resource)
        if path == _MOD_METADATA:
            expanded = ctx.actions.declare_file(ctx.label.name + "/" + _MOD_METADATA)
            ctx.actions.expand_template(
                template = resource,
                output = expanded,
                substitutions = {
                    "${version}": release_version(ctx) or _DEVELOPMENT_VERSION,
                    "${minecraft_version}": MINECRAFT.version,
                    "${loader_version}": FABRIC_LOADER.version,
                    "${java_release}": str(MINECRAFT.java_release),
                },
            )
            resource = expanded
        resources.append(struct(file = resource, path = path))
    if _MOD_METADATA not in [resource.path for resource in resources]:
        fail("a Fabric mod needs a {} at the root of its resources".format(_MOD_METADATA))

    manifest = ctx.actions.declare_file(ctx.label.name + ".MF")
    ctx.actions.write(manifest, _MANIFEST.format(
        namespace = _MAPPING_NAMESPACE,
        minecraft = MINECRAFT.version,
        loader = FABRIC_LOADER.version,
        mixin_group = FABRIC_LOADER.mixin_group,
        mixin_version = FABRIC_LOADER.mixin_version,
    ))

    jar = ctx.actions.declare_file(ctx.label.name + ".jar")
    bundled = depset(ctx.files.jars, transitive = [dep[RikkaJavaInfo].jars for dep in ctx.attr.deps]).to_list()
    libraries = depset(transitive = [dep[RikkaJavaInfo].libraries for dep in ctx.attr.deps])
    classpath = _game_jars(ctx) + bundled
    pairs = []
    for resource in resources:
        pairs.extend([resource.file.path, resource.path])
    ctx.actions.run(
        executable = NIX["bash"],
        outputs = [jar],
        inputs = ctx.files.srcs + classpath + [manifest] + [resource.file for resource in resources],
        arguments = ["-c", _COMPILE.format(
            path = NIX["language_path"],
            java_home = NIX["java_home"],
            release = MINECRAFT.java_release,
            flags = _JAVAC_FLAGS,
            classpath = ":".join([file.path for file in classpath]),
            bundled = " ".join([library.path for library in bundled]),
            sources = " ".join([source.path for source in ctx.files.srcs]),
            output = jar.path,
            manifest = manifest.path,
            date = _JAR_DATE,
        ), "fabric_mod"] + pairs,
        mnemonic = "FabricMod",
        progress_message = "Building Fabric mod %{label}",
        use_default_shell_env = False,
    )
    return [DefaultInfo(files = depset([jar])), FabricModInfo(jar = jar, libraries = libraries)]

fabric_mod = rule(
    implementation = _fabric_mod_impl,
    exec_compatible_with = LANGUAGES,
    doc = "A Fabric mod jar compiled against the pinned Minecraft client and Fabric Loader.",
    attrs = _game_attrs() | VERSION_ATTRS | {
        "srcs": attr.label_list(allow_files = [".java"], mandatory = True),
        "deps": attr.label_list(
            providers = [RikkaJavaInfo],
            doc = "Java libraries compiled against and bundled into the mod jar.",
        ),
        "jars": attr.label_list(
            allow_files = [".jar"],
            doc = "Prebuilt jars, such as pinned Maven artifacts, compiled against and bundled into the mod jar.",
        ),
        "resources": attr.label_list(allow_files = True, mandatory = True),
        "resource_strip_prefix": attr.string(
            default = "src/main/resources",
            doc = "The package-relative folder whose layout the jar keeps.",
        ),
    },
)

def _client_folder_impl(ctx):
    mod = ctx.attr.mod[FabricModInfo]
    jar = ctx.actions.declare_file("{}/{}".format(ctx.label.name, _CLIENT_JAR))
    ctx.actions.symlink(output = jar, target_file = mod.jar)
    outputs = [jar]
    libraries = {}
    for library in mod.libraries.to_list():
        placed = ctx.actions.declare_file("{}/{}/{}".format(ctx.label.name, _CLIENT_LIBRARIES, library.basename))
        ctx.actions.symlink(output = placed, target_file = library)
        outputs.append(placed)
        libraries[library.basename] = None
    if ctx.attr.library not in libraries:
        fail("{} loads no {}".format(ctx.attr.mod.label, ctx.attr.library))
    record = ctx.actions.declare_file("{}/{}".format(ctx.label.name, _CLIENT_RECORD))
    ctx.actions.write(record, json.encode_indent({
        "game": {
            "minecraft": MINECRAFT.version,
            "fabric_loader": FABRIC_LOADER.version,
            "java": MINECRAFT.java_release,
        },
        "library": "{}/{}".format(_CLIENT_LIBRARIES, ctx.attr.library),
        "requires": [],
    }))
    return [DefaultInfo(files = depset([record] + outputs))]

client_folder = rule(
    implementation = _client_folder_impl,
    doc = "A Fabric mod laid out as the launcher installs a released client: `client.json`, the jar and its native libraries, for development runs.",
    attrs = {
        "library": attr.string(mandatory = True, doc = "The file name of the native library the mod loads first."),
        "mod": attr.label(mandatory = True, providers = [FabricModInfo]),
    },
)

def _sha256(ctx, file, path, mnemonic):
    digest = ctx.actions.declare_file(path)
    ctx.actions.run(
        executable = NIX["bash"],
        outputs = [digest],
        inputs = [file],
        arguments = ["-c", _DIGEST, "digest", NIX["language_path"], file.path, digest.path],
        mnemonic = mnemonic,
        progress_message = "Hashing %{input}",
        use_default_shell_env = False,
    )
    return digest

def _quote(text):
    return "'" + text.replace("'", "'\\''") + "'"

def _shell_word(argument):
    for placeholder, value in _LAUNCHER_PLACEHOLDERS.items():
        argument = argument.replace(placeholder, value)
    parts = argument.split(_NATIVES_PLACEHOLDER)
    return "\"$natives\"".join([_quote(part) for part in parts])

def _runfile(file):
    return "$runfiles/" + file.short_path

def _package_path(ctx, name):
    return "/".join([part for part in [ctx.label.package, name] if part])

def _minecraft_client_impl(ctx):
    mods = [mod[FabricModInfo].jar for mod in ctx.attr.mods]
    libraries = depset(transitive = [mod[FabricModInfo].libraries for mod in ctx.attr.mods]).to_list()
    library_dirs = sorted({"$runfiles/" + library.short_path.rpartition("/")[0]: None for library in libraries}.keys())
    classpath = _game_jars(ctx) + mods
    index = ctx.file._asset_index
    launcher = ctx.actions.declare_file(ctx.label.name + ".sh")
    ctx.actions.expand_template(
        template = ctx.file._launcher,
        output = launcher,
        substitutions = {
            "{bash}": NIX["bash"],
            "{label}": str(ctx.label),
            "{run_directory}": _package_path(ctx, _RUN_DIRECTORY),
            "{run_scope}": ctx.attr.run_scope,
            "{assets_directory}": _ASSETS_DIRECTORY,
            "{assets}": index.short_path.rpartition("/indexes/")[0],
            "{library_path}": ":".join(library_dirs + [NIX["runpath"], NIX["minecraft_library_path"]]),
            "{java}": NIX["java_home"] + "/bin/java",
            "{jvm_arguments}": " ".join([_shell_word(argument) for argument in MINECRAFT.jvm_arguments]),
            "{namespace}": _MAPPING_NAMESPACE,
            "{remap_type}": _MIXIN_REMAP_TYPE,
            "{log4j}": _runfile(ctx.file._log4j),
            "{classpath}": ":".join([_runfile(file) for file in classpath]),
            "{main_class}": FABRIC_LOADER.main_class,
            "{asset_index}": MINECRAFT.asset_index,
        },
        is_executable = True,
    )
    runfiles = ctx.runfiles(files = classpath + libraries + [index, ctx.file._log4j] + ctx.files._asset_objects)
    return [
        DefaultInfo(executable = launcher, runfiles = runfiles),
        RunEnvironmentInfo(environment = SHIPPED_ENV),
    ]

minecraft_client = rule(
    implementation = _minecraft_client_impl,
    exec_compatible_with = LANGUAGES,
    executable = True,
    doc = "Starts the pinned Minecraft client under Fabric Loader with the given mods, in `<package>/run` or in `$RIKKA_MINECRAFT_RUN`.",
    attrs = _game_attrs() | realising(REALISED.languages, REALISED.minecraft) | {
        "mods": attr.label_list(providers = [FabricModInfo]),
        "run_scope": attr.string(
            default = _RUN_SCOPE_WORKTREE,
            values = [_RUN_SCOPE_WORKTREE, _RUN_SCOPE_MAIN_CHECKOUT],
            doc = "Whose `<package>/run` the game uses: each worktree's own, or the main checkout's, which every worktree links to.",
        ),
        "_asset_index": attr.label(default = "@minecraft_assets//:index", allow_single_file = True),
        "_asset_objects": attr.label(default = "@minecraft_assets//:objects", allow_files = True),
        "_log4j": attr.label(default = Label("//bazel/minecraft:log4j2.xml"), allow_single_file = True),
        "_launcher": attr.label(default = Label("//bazel/minecraft:client.sh.tpl"), allow_single_file = True),
    },
)

def _minecraft_sources_impl(ctx):
    sources = ctx.actions.declare_file("{}/minecraft-{}-sources.jar".format(ctx.label.name, MINECRAFT.version))
    client = ctx.file._client
    arguments = ctx.actions.args()
    arguments.add("-jar", ctx.file._vineflower)
    arguments.add_all([
        "--log-level=warn",
        "--indent-string=\t",
        "--bytecode-source-mapping",
        "--file",
    ])
    arguments.add_all(ctx.files._libraries, format_each = "--add-external=%s")
    arguments.add_all([client, sources])
    ctx.actions.run(
        executable = NIX["java_home"] + "/bin/java",
        outputs = [sources],
        inputs = [ctx.file._vineflower, client] + ctx.files._libraries,
        arguments = [arguments],
        mnemonic = "Decompile",
        progress_message = "Decompiling Minecraft {}".format(MINECRAFT.version),
        use_default_shell_env = False,
    )
    digest = _sha256(ctx, sources, "{}/{}{}".format(ctx.label.name, sources.basename, _DIGEST_SUFFIX), "SourcesDigest")
    unpacker = ctx.actions.declare_file(ctx.label.name + ".sh")
    ctx.actions.expand_template(
        template = ctx.file._unpacker,
        output = unpacker,
        substitutions = {
            "{bash}": NIX["bash"],
            "{label}": str(ctx.label),
            "{jar}": NIX["java_home"] + "/bin/jar",
            "{sources}": sources.short_path,
            "{digest}": digest.short_path,
            "{cache}": _SOURCES_CACHE,
            "{retention_days}": str(_SOURCES_RETENTION_DAYS),
            "{destination}": _package_path(ctx, _SOURCES_DIRECTORY),
            "{version}": MINECRAFT.version,
        },
        is_executable = True,
    )
    return [DefaultInfo(
        executable = unpacker,
        files = depset([sources]),
        runfiles = ctx.runfiles(files = [sources, digest]),
    )]

minecraft_sources = rule(
    implementation = _minecraft_sources_impl,
    exec_compatible_with = LANGUAGES,
    executable = True,
    doc = "The pinned Minecraft client decompiled by Vineflower; running it unpacks the sources into a cache shared by every checkout, keyed by their digest, and links `<package>/mcsrc` to them.",
    attrs = realising(REALISED.languages) | {
        "_client": attr.label(default = "@minecraft//:client", allow_single_file = True),
        "_libraries": attr.label(default = "@minecraft//:libraries", allow_files = True),
        "_vineflower": attr.label(default = "@minecraft//:vineflower", allow_single_file = True),
        "_unpacker": attr.label(default = Label("//bazel/minecraft:sources.sh.tpl"), allow_single_file = True),
    },
)
