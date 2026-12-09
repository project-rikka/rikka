"""Builds rikka-gecko from the pinned Firefox source tarball, the engine's patches and its project.

The work tree lives in `rikka-gecko/` under the temporary folder, which executors size for the
build (their workspace disk only fits the inputs). A recycled executor keeps it between actions,
so a later build only re-applies the patches that changed, mirrors the project and lets mach
rebuild what those edits reach; a fresh executor starts from the tarball.
"""

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

STATE = "rikka-gecko"

STATE_FORMAT = "1"

PATCH_SUFFIX = ".patch"

PROJECT = "rikka"

PROJECT_CONFIG = "config"

VERSION_FILES = ("browser/config/version.txt", "browser/config/version_display.txt")

SOURCE_STAMP = "sourcestamp.txt"

PACKAGE = Path("dist/rikka-gecko")

THINLTO_CACHE_POLICY = "cache_size_bytes=24g"

CHUNK = 1 << 20

OWNER_WRITE = 0o200


class BuildError(Exception):
    pass


class Work:
    def __init__(self, root: Path):
        self.root = root
        self.key = root / "key"
        self.ready = root / "ready"
        self.firefox = root / "firefox"
        self.applied = root / "applied"
        self.objdir = root / "obj"
        self.thinlto = root / "thinlto"
        self.mozconfig = root / "mozconfig"
        self.home = root / "home"
        self.temporary = root / "tmp"
        self.state = root / "mozbuild"

    def claim(self, key: str) -> None:
        """Keeps the tree when it was built from the same tarball and toolchain, else starts over."""
        if self.key.is_file() and self.key.read_text() == key:
            return
        if self.root.exists():
            print("rikka-gecko-build: starting from the tarball", file=sys.stderr)
            shutil.rmtree(self.root)
        self.root.mkdir(parents=True)
        self.key.write_text(key)

    def reset_temporary(self) -> None:
        shutil.rmtree(self.temporary, ignore_errors=True)
        for folder in (self.home, self.temporary, self.state, self.thinlto):
            folder.mkdir(parents=True, exist_ok=True)


class Toolchain:
    def __init__(self, path: Path, work: Work):
        description = json.loads(path.read_text())
        self.libclang = description["libclang"]
        self.wasi_sysroot = description["wasi_sysroot"]
        self.environment = dict(description["environment"])
        self.environment.update(
            HOME=str(work.home), TMPDIR=str(work.temporary), LANG="C.UTF-8", TZ="UTC"
        )

    def run(self, arguments: list, cwd: Path, extra: dict | None = None) -> None:
        environment = dict(self.environment)
        environment.update(extra or {})
        completed = subprocess.run(arguments, cwd=cwd, env=environment)
        if completed.returncode != 0:
            raise BuildError(f"{arguments[0]} {arguments[1]} failed with status {completed.returncode}")


def digest(path: Path) -> str:
    hasher = hashlib.sha256()
    with path.open("rb") as stream:
        while chunk := stream.read(CHUNK):
            hasher.update(chunk)
    return hasher.hexdigest()


def write_changed(path: Path, contents: bytes) -> None:
    """Writes only differing contents, so mach sees unchanged files as unchanged."""
    if path.is_file() and path.read_bytes() == contents:
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(contents)


def files_under(root: Path) -> dict:
    return {
        path.relative_to(root).as_posix(): path
        for path in root.rglob("*")
        if path.is_file() or path.is_symlink()
    }


def unpack(toolchain: Toolchain, work: Work, tarball: Path) -> None:
    shutil.rmtree(work.firefox, ignore_errors=True)
    shutil.rmtree(work.applied, ignore_errors=True)
    shutil.rmtree(work.objdir, ignore_errors=True)
    work.firefox.mkdir(parents=True)
    work.applied.mkdir(parents=True)
    toolchain.run(
        ["tar", "--extract", "--use-compress-program=xz -T0", "--strip-components=1", "--file", str(tarball)],
        cwd=work.firefox,
    )


def patch(toolchain: Toolchain, work: Work, patch_file: Path, reverse: bool) -> None:
    arguments = ["patch", "--strip=1", "--batch", "--silent", "--no-backup-if-mismatch"]
    arguments.append("--reverse" if reverse else "--forward")
    toolchain.run(arguments + ["--input", str(patch_file.resolve())], cwd=work.firefox)


def sync_patches(toolchain: Toolchain, work: Work, patches: Path) -> None:
    """Reverts the applied patches that changed or went away, then applies the new and changed ones."""
    wanted = {name: path for name, path in files_under(patches).items() if name.endswith(PATCH_SUFFIX)}
    applied = files_under(work.applied)
    stale = sorted(
        (name for name in applied if name not in wanted or applied[name].read_bytes() != wanted[name].read_bytes()),
        reverse=True,
    )
    for name in stale:
        patch(toolchain, work, applied[name], reverse=True)
        applied[name].unlink()
    for name in sorted(wanted):
        recorded = work.applied / name
        if recorded.is_file():
            continue
        patch(toolchain, work, wanted[name], reverse=False)
        recorded.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(wanted[name], recorded)


def mirror_project(work: Work, project: Path) -> None:
    installed = work.firefox / PROJECT
    wanted = files_under(project)
    for name, path in files_under(installed).items():
        if name.split("/", 1)[0] != PROJECT_CONFIG and name not in wanted:
            path.unlink()
    for name, source in wanted.items():
        target = installed / name
        write_changed(target, source.read_bytes())
        os.chmod(target, source.stat().st_mode | OWNER_WRITE)
    for file in VERSION_FILES:
        source = work.firefox / file
        write_changed(installed / PROJECT_CONFIG / source.name, source.read_bytes())


def prepare(toolchain: Toolchain, work: Work, tarball: Path, engine: Path) -> None:
    if not work.ready.is_file():
        unpack(toolchain, work, tarball)
    else:
        work.ready.unlink()
    sync_patches(toolchain, work, engine / "patches")
    mirror_project(work, engine / PROJECT)
    work.ready.touch()


def configure(toolchain: Toolchain, work: Work, mozconfig: Path) -> None:
    generated = "\n".join(
        [
            f'. "{mozconfig.resolve()}"',
            f"ac_add_options --with-libclang-path={toolchain.libclang}",
            f"ac_add_options --with-wasi-sysroot={toolchain.wasi_sysroot}",
            "",
        ]
    )
    write_changed(work.mozconfig, generated.encode())


def mach(toolchain: Toolchain, work: Work, task: list) -> None:
    stamp = (work.firefox / SOURCE_STAMP).read_text().splitlines()
    if not stamp or not stamp[0].strip():
        raise BuildError(f"{work.firefox / SOURCE_STAMP} names no build date")
    linker = toolchain.environment.get("LDFLAGS", "")
    thinlto = f"-Wl,--thinlto-cache-dir={work.thinlto} -Wl,--thinlto-cache-policy={THINLTO_CACHE_POLICY}"
    toolchain.run(
        ["python3", "mach", "--no-interactive", *task],
        cwd=work.firefox,
        extra={
            "MOZCONFIG": str(work.mozconfig),
            "MOZ_OBJDIR": str(work.objdir),
            "MOZBUILD_STATE_PATH": str(work.state),
            "MOZ_BUILD_DATE": stamp[0].strip(),
            "LDFLAGS": f"{linker} {thinlto}".strip(),
        },
    )


def copy_package(work: Work, out: Path) -> None:
    out.mkdir(parents=True, exist_ok=True)
    shutil.copytree(work.objdir / PACKAGE, out, dirs_exist_ok=True)


def main() -> int:
    parser = argparse.ArgumentParser(prog="rikka-gecko-build")
    parser.add_argument("--source", type=Path, required=True)
    parser.add_argument("--engine", type=Path, required=True)
    parser.add_argument("--toolchain", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    arguments = parser.parse_args()

    work = Work(Path(tempfile.gettempdir()).resolve() / STATE)
    key = "\n".join([STATE_FORMAT, str(arguments.toolchain), digest(arguments.source), ""])
    try:
        work.claim(key)
        work.reset_temporary()
        toolchain = Toolchain(arguments.toolchain, work)
        prepare(toolchain, work, arguments.source.resolve(), arguments.engine.resolve())
        configure(toolchain, work, arguments.engine / "mozconfig")
        mach(toolchain, work, ["build", "--keep-going"])
        mach(toolchain, work, ["package"])
        copy_package(work, arguments.out.resolve())
    except (BuildError, OSError, KeyError, json.JSONDecodeError) as error:
        print(f"rikka-gecko-build: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
