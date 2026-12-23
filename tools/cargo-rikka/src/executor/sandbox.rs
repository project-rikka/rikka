use std::path::{Path, PathBuf};
use std::process::Stdio;

use tokio::process::Command;

use crate::actions::{Action, Devices, ROOT};

const DEVICE_TREES: [&str; 3] = ["/dev", "/sys", "/run"];

#[derive(Clone, Debug)]
pub(crate) struct Sandbox {
    pub(crate) bwrap: PathBuf,
    pub(crate) tools: PathBuf,
    pub(crate) accounts: PathBuf,
}

impl Sandbox {
    pub(crate) fn command(
        &self,
        action: &Action,
        root: &Path,
        incremental: Option<(&Path, &str)>,
    ) -> Command {
        let mut command = Command::new(&self.bwrap);
        command
            .args(["--unshare-all", "--die-with-parent", "--clearenv"])
            .args(["--uid", "0", "--gid", "0", "--hostname", "localhost"])
            .args(["--ro-bind", "/nix/store", "/nix/store"])
            .args(["--proc", "/proc"])
            .args(["--perms", "1777", "--tmpfs", "/tmp"])
            .args(["--dir", "/var/empty", "--dir", "/usr/bin"])
            .args(["--symlink", "/bin/env", "/usr/bin/env"])
            .arg("--ro-bind")
            .arg(&self.tools)
            .arg("/bin")
            .arg("--ro-bind")
            .arg(&self.accounts)
            .arg("/etc")
            .arg("--bind")
            .arg(root)
            .arg(ROOT)
            .args(["--chdir", ROOT])
            .args(["--setenv", "HOME", "/var/empty"]);
        match action.devices {
            Devices::None => {
                command.args(["--dev", "/dev"]);
            }
            Devices::System => {
                for tree in DEVICE_TREES {
                    command.args(["--dev-bind-try", tree, tree]);
                }
            }
        }
        if let Some((state, inside)) = incremental {
            command
                .arg("--bind")
                .arg(state)
                .arg(format!("{ROOT}/{inside}"));
        }
        for (name, value) in &action.environment {
            command.arg("--setenv").arg(name).arg(value);
        }
        command
            .arg("--")
            .args(&action.arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        command
    }
}
