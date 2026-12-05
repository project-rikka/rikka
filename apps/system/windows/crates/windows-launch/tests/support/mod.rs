use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead as _, BufReader};
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use rustix::fs::{CWD, FileType, Mode, mknodat};
use tempfile::TempDir;
use windows_launch::{Host, Launcher, Supervisor};
use windows_prefix::{Prefix, Prefixes};
use windows_runner::{Runner, Runners};
use windows_runtime::{InstalledRuntime, RuntimeId, Runtimes};

pub(crate) const WINEWAYLAND: &str = "files/lib/wine/x86_64-unix/winewayland.so";

pub(crate) const NVAPI: &str = "files/lib/wine/nvapi";

pub(crate) const PROTONFIXES: &str = "protonfixes";

pub(crate) const DXVK_LOW_LATENCY: &str = "files/lib/wine/dxvk-low-latency";

const RUNNER_MANIFEST: &str = "\"manifest\"\n{\n  \"version\" \"2\"\n  \"commandline\" \"/proton %verb%\"\n  \"require_tool_appid\" \"4183110\"\n  \"use_sessions\" \"1\"\n  \"compatmanager_layer_name\" \"proton\"\n}\n";

const RUNTIME_MANIFEST: &str = "\"manifest\"\n{\n\t\"commandline\" \"/_v2-entry-point --verb=%verb% --\"\n\t\"version\" \"2\"\n\t\"use_tool_subprocess_reaper\" \"1\"\n\t\"compatmanager_layer_name\" \"container-runtime\"\n}\n";

const RUNTIME_VERSIONS: &str = "#Name\tVersion\t\tRuntime\tRuntime_Version\tComment\ndepot\t4.0.20261110.1\t\t\t# Overall version number\n";

const HOST: &str = "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$FAKE_TRACE/host.args\"\nexec \"$@\"\n";

const ENTRY_POINT: &str = "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$FAKE_TRACE/entry.args\"\nwhile [ \"$1\" != -- ]; do shift; done\nshift\nexec \"$@\"\n";

const GAMESCOPE: &str = "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$FAKE_TRACE/gamescope.args\"\nwhile [ \"$1\" != -- ]; do shift; done\nshift\nexec \"$@\"\n";

const PROTON: &str = r#"#!/bin/sh
verb=$1
shift
printf '%s\n' "$verb" "$@" > "$FAKE_TRACE/proton.args"
env > "$FAKE_TRACE/proton.env"
pwd > "$FAKE_TRACE/proton.cwd"
echo "fake proton $verb $*"
pfx=$STEAM_COMPAT_DATA_PATH/pfx
if [ ! -d "$pfx/drive_c" ]; then
    mkdir -p "$pfx/drive_c/windows/system32" "$pfx/drive_c/windows/syswow64" "$pfx/dosdevices"
    printf 'WINE REGISTRY Version 2\n;; All keys relative to \\\\Machine\n\n#arch=win64\n\n' > "$pfx/system.reg"
    printf 'WINE REGISTRY Version 2\n;; All keys relative to \\\\User\\\\S-1-5-21-0-0-0-1000\n\n#arch=win64\n\n' > "$pfx/user.reg"
    printf 'WINE REGISTRY Version 2\n;; All keys relative to \\\\User\\\\.Default\n\n#arch=win64\n\n' > "$pfx/userdef.reg"
    ln -s ../drive_c "$pfx/dosdevices/c:"
fi
if [ "$verb" != runinprefix ] && [ ! -e "$pfx/dosdevices/z:" ]; then
    ln -s / "$pfx/dosdevices/z:"
fi
case "${FAKE_MODE:-exit}" in
    hang)
        sleep 600 &
        client=$!
        echo "$client" >> "$STEAM_COMPAT_DATA_PATH/fake-clients"
        echo "$client" > "$FAKE_FIFO"
        wait "$client"
        ;;
    gate)
        read -r line < "$FAKE_FIFO"
        exit 7
        ;;
    *)
        exit "${FAKE_EXIT:-0}"
        ;;
esac
"#;

const WINESERVER: &str = r#"#!/bin/sh
printf '%s %s\n' "$1" "$WINEPREFIX" >> "$FAKE_TRACE/wineserver.args"
if [ "$1" = -k ]; then
    clients=$WINEPREFIX/../fake-clients
    [ -f "$clients" ] || exit 1
    kill $(cat "$clients")
    rm "$clients"
fi
"#;

pub(crate) struct Fixture {
    pub(crate) folder: TempDir,
    pub(crate) runners: Runners,
    pub(crate) runtime: InstalledRuntime,
    pub(crate) prefixes: Prefixes,
}

impl Fixture {
    pub(crate) fn new() -> Fixture {
        let folder = tempfile::tempdir().expect("scratch folder");
        let runners = Runners::new(
            folder.path().join("runners"),
            folder.path().join("downloads"),
        );
        let runtimes = Runtimes::new(
            folder.path().join("runtimes"),
            folder.path().join("downloads"),
        );
        let runtime_path = runtimes.path(RuntimeId::SteamRt4);
        fs::create_dir_all(&runtime_path).expect("runtime folder");
        fs::write(runtime_path.join("VERSIONS.txt"), RUNTIME_VERSIONS).expect("versions");
        fs::write(runtime_path.join("toolmanifest.vdf"), RUNTIME_MANIFEST).expect("manifest");
        executable(&runtime_path.join("_v2-entry-point"), ENTRY_POINT);
        let runtime = runtimes
            .installed(RuntimeId::SteamRt4)
            .expect("runtime loads")
            .expect("runtime installed");
        fs::create_dir_all(folder.path().join("trace")).expect("trace folder");
        let prefixes = Prefixes::new(folder.path().join("prefixes"));
        Fixture {
            folder,
            runners,
            runtime,
            prefixes,
        }
    }

    pub(crate) fn path(&self) -> &Path {
        self.folder.path()
    }

    pub(crate) fn runner(&self, name: &str, evidence: &[&str]) -> Runner {
        let path = self.runners.root().join(name);
        fs::create_dir_all(&path).expect("runner folder");
        fs::write(path.join("toolmanifest.vdf"), RUNNER_MANIFEST).expect("runner manifest");
        executable(&path.join("proton"), PROTON);
        fs::create_dir_all(path.join("files/bin")).expect("runner bin folder");
        executable(&path.join("files/bin/wineserver"), WINESERVER);
        for relative in evidence {
            let file = path.join(relative);
            fs::create_dir_all(file.parent().expect("evidence parent")).expect("evidence folder");
            fs::write(file, b"").expect("evidence");
        }
        self.runners.get(name).expect("runner loads")
    }

    pub(crate) fn prefix(&self, name: &str) -> Prefix {
        self.prefixes.create(name).expect("prefix created").prefix
    }

    pub(crate) fn host(&self) -> Host {
        let wrapper = self.path().join("host/bin/rikka-windows-host");
        if !wrapper.exists() {
            fs::create_dir_all(wrapper.parent().expect("host bin")).expect("host folder");
            executable(&wrapper, HOST);
        }
        Host::new(wrapper)
    }

    pub(crate) fn gamescope(&self) -> PathBuf {
        let path = self.path().join("bin/gamescope");
        if !path.exists() {
            fs::create_dir_all(path.parent().expect("bin")).expect("bin folder");
            executable(&path, GAMESCOPE);
        }
        path
    }

    pub(crate) fn supervisor(&self) -> Supervisor {
        Supervisor::new(
            self.path().join("run/sessions"),
            self.path().join("state/logs"),
        )
    }

    pub(crate) fn launcher(&self) -> Launcher {
        Launcher::new(self.host(), self.supervisor()).with_environment([
            ("PATH", std::env::var_os("PATH").unwrap_or_default()),
            ("FAKE_TRACE", self.trace().into_os_string()),
        ])
    }

    pub(crate) fn trace(&self) -> PathBuf {
        self.path().join("trace")
    }

    pub(crate) fn traced(&self, name: &str) -> Vec<String> {
        fs::read_to_string(self.trace().join(name))
            .expect("trace written")
            .lines()
            .map(str::to_owned)
            .collect()
    }

    pub(crate) fn traced_env(&self) -> BTreeMap<String, String> {
        self.traced("proton.env")
            .into_iter()
            .filter_map(|line| {
                line.split_once('=')
                    .map(|(name, value)| (name.to_owned(), value.to_owned()))
            })
            .collect()
    }

    pub(crate) fn fifo(&self, name: &str) -> PathBuf {
        let path = self.path().join(name);
        mknodat(CWD, &path, FileType::Fifo, Mode::from_raw_mode(0o600), 0).expect("fifo");
        path
    }
}

pub(crate) fn read_line(fifo: &Path) -> String {
    let mut line = String::new();
    BufReader::new(fs::File::open(fifo).expect("fifo opens"))
        .read_line(&mut line)
        .expect("fifo line");
    line.trim().to_owned()
}

pub(crate) fn copy_runtime(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("runtime folder");
    for file in ["VERSIONS.txt", "toolmanifest.vdf", "_v2-entry-point"] {
        fs::copy(from.join(file), to.join(file)).expect("runtime file");
    }
}

fn executable(path: &Path, script: &str) {
    fs::write(path, script).expect("script");
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("script mode");
}
