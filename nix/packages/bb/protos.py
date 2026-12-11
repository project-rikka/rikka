"""Generates BuildBuddy's Go protobuf packages the way its Bazel rules do.

BuildBuddy keeps no generated code in its repository: `go_proto_library` targets in `proto/**/BUILD`
name each package's import path, and `proto/defs.bzl` adds vtprotobuf to every package and wire views
to packages with `views = True`. This reads those targets with buildozer and runs protoc once for
the messages, services and vtprotobuf helpers, and once more for the views, whose plugin needs the
former.
"""

import argparse
import pathlib
import shutil
import subprocess
import tempfile

MODULE = "github.com/buildbuddy-io/buildbuddy"

VTPROTO_FEATURES = "features=marshal+unmarshal+size+pool+clone"

MISSING = "(missing)"


def buildozer(source: pathlib.Path, command: str, query: str) -> list[list[str]]:
    printed = subprocess.run(
        ["buildozer", command, query],
        cwd=source,
        capture_output=True,
        text=True,
    )
    if printed.returncode not in (0, 3):
        raise SystemExit(f"buildozer {command} {query} failed:\n{printed.stderr}")
    return [line.split(" ", 1) for line in printed.stdout.splitlines() if line]


def package_of(label: str) -> str:
    return label.removeprefix("//").split(":", 1)[0]


def proto_sources(source: pathlib.Path) -> dict[str, list[str]]:
    sources = {}
    for label, srcs in buildozer(source, "print label srcs", "//proto/...:%proto_library"):
        package = package_of(label)
        files = srcs.strip("[]").split()
        sources[label] = [f"{package}/{name}" for name in files]
    return sources


def go_packages(source: pathlib.Path) -> list[tuple[str, str, bool]]:
    attributes = buildozer(
        source, "print label importpath proto views", "//proto/...:%go_proto_library"
    )
    packages = []
    for label, rest in attributes:
        importpath, proto, views = rest.split(" ")
        if proto == MISSING:
            raise SystemExit(f"{label} names no proto_library")
        if not proto.startswith("//"):
            proto = f"//{package_of(label)}{proto}" if proto.startswith(":") else proto
        packages.append((importpath, proto, views == "True"))
    return packages


def protoc(includes: list[pathlib.Path], plugins: list[tuple[str, list[str]]], files: list[str], cwd: pathlib.Path, out: pathlib.Path, programs: list[str] = []):
    arguments = ["protoc", *(f"-I{include}" for include in includes), *programs]
    for plugin, options in plugins:
        arguments.append(f"--{plugin}_out={out}")
        if options:
            arguments.append(f"--{plugin}_opt={','.join(options)}")
    subprocess.run([*arguments, *files], cwd=cwd, check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=pathlib.Path, required=True, help="the BuildBuddy checkout")
    parser.add_argument("--include", type=pathlib.Path, action="append", default=[], help="a directory imported protos live in")
    parser.add_argument(
        "--view-plugin",
        help="the built protoc-gen-go-vtproto-view; given, only the views are generated, "
        "since the plugin itself needs the generated packages",
    )
    arguments = parser.parse_args()
    source = arguments.source.resolve()

    sources = proto_sources(source)
    mappings = []
    files = []
    viewed = []
    for importpath, proto, views in go_packages(source):
        if proto not in sources:
            print(f"skipping {importpath}: {proto} is not a proto_library of this repository")
            continue
        for file in sources[proto]:
            mappings.append(f"M{file}={importpath}")
            files.append(file)
            if views:
                viewed.append(file)

    includes = [source, *arguments.include]
    with tempfile.TemporaryDirectory() as scratch:
        out = pathlib.Path(scratch)
        if arguments.view_plugin is None:
            protoc(
                includes,
                [
                    ("go", mappings),
                    ("go-grpc", mappings),
                    ("go-vtproto", [*mappings, VTPROTO_FEATURES]),
                ],
                files,
                source,
                out,
            )
        elif viewed:
            view_plugin = pathlib.Path(arguments.view_plugin).resolve()
            protoc(
                includes,
                [("go-vtproto-view", mappings)],
                viewed,
                source,
                out,
                [f"--plugin=protoc-gen-go-vtproto-view={view_plugin}"],
            )
        shutil.copytree(out / MODULE, source, dirs_exist_ok=True)


if __name__ == "__main__":
    main()
