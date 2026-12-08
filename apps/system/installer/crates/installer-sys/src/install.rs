use std::path::Path;

use installer_core::{
    Answers, BINARY_CACHE, Filesystem, Format, Layout, Location, Planned, SECRETS_DIR,
    SECRETS_MODE, TARGET_ROOT, generate,
};

use rikka_backup::{HOME_STATE, PENDING};

use crate::{backups::mounted_drives, command::Command, error::Result, host::Host, stage::Stage};

const UDEV_TIMEOUT: &str = "--timeout=30";

#[derive(Clone, Debug)]
pub enum Event {
    Planned(Vec<Stage>),
    Entered(Stage),
    Log(String),
    Finished,
    Failed(String),
}

pub fn install(host: &dyn Host, answers: &Answers, report: &mut dyn FnMut(Event)) {
    let layout = match answers.storage.layout() {
        Ok(layout) => layout,
        Err(error) => {
            report(Event::Failed(error.to_string()));
            return;
        }
    };

    let stages = Stage::plan(answers, &layout);
    report(Event::Planned(stages.clone()));

    let mut run = Run {
        host,
        answers,
        layout: &layout,
        acquired: Acquired::default(),
        report,
    };

    run.release_drives();
    match run.all(&stages) {
        Ok(()) => run.report(Event::Finished),
        Err(error) => {
            run.roll_back();
            run.report(Event::Failed(error.to_string()));
        }
    }
}

struct Run<'a> {
    host: &'a dyn Host,
    answers: &'a Answers,
    layout: &'a Layout,
    acquired: Acquired,
    report: &'a mut dyn FnMut(Event),
}

#[derive(Default)]
struct Acquired {
    swaps: Vec<String>,
    mappers: Vec<String>,
    mounted: bool,
}

impl Run<'_> {
    fn all(&mut self, stages: &[Stage]) -> Result<()> {
        for stage in stages {
            self.report(Event::Entered(*stage));
            match stage {
                Stage::Partition => self.partition()?,
                Stage::Encrypt => self.encrypt()?,
                Stage::Format => self.format()?,
                Stage::Mount => self.mount()?,
                Stage::Scan => self.scan()?,
                Stage::Configure => self.configure()?,
                Stage::Install => self.nixos_install()?,
                Stage::Handover => self.hand_over()?,
                Stage::Finish => self.finish()?,
            }
        }
        Ok(())
    }

    fn report(&mut self, event: Event) {
        (self.report)(event);
    }

    fn log(&mut self, line: impl Into<String>) {
        self.report(Event::Log(line.into()));
    }

    fn run(&mut self, command: Command) -> Result<()> {
        self.log(format!("$ {command}"));
        let report = &mut *self.report;
        self.host.run_logged(&command, &mut |line| {
            report(Event::Log(line.to_owned()));
        })?;
        Ok(())
    }

    fn partition(&mut self) -> Result<()> {
        let layout = self.layout;
        let mut created = Vec::new();

        for plan in layout.disks() {
            if !layout.rewrites_table(plan) {
                continue;
            }
            let disk = plan.disk().path.clone();
            let sector = plan.disk().sector_size;
            let mut edits = Vec::new();

            if plan.is_wiped() {
                self.run(Command::new("wipefs").args(["--all", "--force", &disk]))?;
                self.run(Command::new("sgdisk").args(["--zap-all", &disk]))?;
                edits.push("--clear".to_owned());
            } else {
                edits.extend(
                    plan.deleted()
                        .iter()
                        .map(|old| format!("--delete={}", old.number)),
                );
            }

            for partition in plan.created() {
                let number = partition.number;
                let first = partition.extent.start / sector;
                let last = partition.extent.end() / sector - 1;
                edits.push(format!("--new={number}:{first}:{last}"));
                edits.push(format!(
                    "--typecode={number}:{}",
                    type_code(layout, partition)
                ));
                edits.push(format!(
                    "--change-name={number}:{}",
                    layout.gpt_name(partition)
                ));
                created.push(partition.node.clone());
            }

            for (partition, kind) in layout.retyped(plan) {
                let code = kind.gpt_code().expect("a retyped partition has a GPT type");
                edits.push(format!("--typecode={}:{code}", partition.number));
            }

            self.run(Command::new("sgdisk").args(edits).arg(&disk))?;
        }

        self.settle()?;
        if created.is_empty() {
            return Ok(());
        }
        self.run(
            Command::new("udevadm")
                .args(["wait", "--settle", UDEV_TIMEOUT])
                .args(created),
        )
    }

    fn release_drives(&mut self) {
        for drive in mounted_drives(self.host) {
            self.run_best_effort(Command::new("umount").arg(drive));
        }
    }

    fn settle(&mut self) -> Result<()> {
        self.run(Command::new("udevadm").args(["settle", UDEV_TIMEOUT]))
    }

    fn roll_back(&mut self) {
        let acquired = std::mem::take(&mut self.acquired);
        if acquired.swaps.is_empty() && acquired.mappers.is_empty() && !acquired.mounted {
            return;
        }
        self.log("Rolling back".to_owned());

        for swap in &acquired.swaps {
            self.run_best_effort(Command::new("swapoff").arg(swap));
        }
        if acquired.mounted {
            self.run_best_effort(Command::new("umount").args(["--recursive", TARGET_ROOT]));
        }
        for name in acquired.mappers.iter().rev() {
            self.run_best_effort(Command::new("cryptsetup").args(["close", name]));
        }
    }

    fn run_best_effort(&mut self, command: Command) {
        self.log(format!("$ {command}"));
        let report = &mut *self.report;
        let outcome = self.host.execute(&command, &mut |line| {
            report(Event::Log(line.to_owned()));
        });
        match outcome {
            Ok(output) if output.succeeded() => {}
            Ok(output) => self.log(format!("failed: {command} (exit {})", output.status)),
            Err(error) => self.log(format!("failed: {error}")),
        }
    }

    fn wipe_signatures(&mut self, node: &str) -> Result<()> {
        self.run(Command::new("wipefs").args(["--all", "--force", node]))
    }

    fn encrypt(&mut self) -> Result<()> {
        let layout = self.layout;
        for plan in layout.disks() {
            for partition in plan.partitions().iter().filter(|p| p.encrypted()) {
                let node = partition.node.clone();
                let name = layout
                    .mapper(partition)
                    .expect("an encrypted partition has a mapping");

                self.wipe_signatures(&node)?;
                self.log(format!(
                    "Creating the LUKS2 container on {node} (argon2id takes a few seconds)"
                ));
                self.run(
                    Command::new("cryptsetup")
                        .args([
                            "luksFormat",
                            "--type",
                            "luks2",
                            "--pbkdf",
                            "argon2id",
                            "--batch-mode",
                            "--key-file",
                            "-",
                            &node,
                        ])
                        .stdin(self.answers.storage.passphrase.clone()),
                )?;

                let mut open = Command::new("cryptsetup").args(["open", "--key-file", "-"]);
                if plan.disk().kind.trims() {
                    open = open.args(["--persistent", "--allow-discards"]);
                }
                self.run(
                    open.args([&node, &name])
                        .stdin(self.answers.storage.passphrase.clone()),
                )?;
                self.acquired.mappers.push(name);
            }
        }
        Ok(())
    }

    fn format(&mut self) -> Result<()> {
        let layout = self.layout;
        for (partition, format) in layout.formatted() {
            let device = layout.device(partition);
            let label = layout.filesystem_label(partition);
            if !format.encrypt {
                self.wipe_signatures(&partition.node)?;
            }
            match format.filesystem {
                Filesystem::Fat32 => {
                    self.run(Command::new("mkfs.fat").args(["-F", "32", "-n", &label, &device]))?;
                }
                Filesystem::Ext4 => {
                    self.run(Command::new("mkfs.ext4").args(["-F", "-L", &label, &device]))?;
                }
                Filesystem::Btrfs => {
                    self.run(
                        Command::new("mkfs.btrfs").args(["--force", "--label", &label, &device]),
                    )?;
                }
                Filesystem::Swap => {
                    self.run(Command::new("mkswap").args(["--label", &label, &device]))?;
                    self.run(Command::new("swapon").arg(&device))?;
                    self.acquired.swaps.push(device);
                }
            }
        }

        self.settle()?;

        for (partition, format) in layout.formatted() {
            self.make_subvolumes(&layout.device(partition), format)?;
        }
        Ok(())
    }

    fn make_subvolumes(&mut self, device: &str, format: &Format) -> Result<()> {
        if format.filesystem != Filesystem::Btrfs || format.subvolumes.is_empty() {
            return Ok(());
        }
        self.mount_device(Filesystem::Btrfs.fstype(), &[], device, TARGET_ROOT)?;
        for subvolume in &format.subvolumes {
            self.run(Command::new("btrfs").args([
                "subvolume",
                "create",
                &format!("{TARGET_ROOT}/{}", subvolume.name),
            ]))?;
        }
        self.run(Command::new("umount").arg(TARGET_ROOT))?;
        self.acquired.mounted = false;
        Ok(())
    }

    fn mount_device(
        &mut self,
        kind: &str,
        options: &[String],
        device: &str,
        at: &str,
    ) -> Result<()> {
        let mut command = Command::new("mount").args(["-t", kind]);
        if !options.is_empty() {
            command = command.args(["-o".to_owned(), options.join(",")]);
        }
        self.run(command.args([device, at]))?;
        self.acquired.mounted = true;
        Ok(())
    }

    fn mount(&mut self) -> Result<()> {
        for mount in self.layout.mounts() {
            let target = match mount.point.as_str() {
                "/" => TARGET_ROOT.to_owned(),
                point => {
                    let target = format!("{TARGET_ROOT}{point}");
                    self.mkdir(&target, 0o755)?;
                    target
                }
            };
            self.mount_device(
                &mount.fstype,
                &mount.mount_options(),
                &mount.device,
                &target,
            )?;
        }
        Ok(())
    }

    fn scan(&mut self) -> Result<()> {
        self.log("Generating hardware configuration".to_owned());
        self.run(Command::new("nixos-generate-config").args(["--root", TARGET_ROOT]))
    }

    fn configure(&mut self) -> Result<()> {
        let files = generate(self.answers)?;

        self.mkdir(&format!("{TARGET_ROOT}{SECRETS_DIR}"), SECRETS_MODE)?;
        let location = Location::standard();
        self.mkdir(&on_target(location.flake()), 0o755)?;
        self.mkdir(&on_target(location.modules()), 0o755)?;

        for file in files {
            let path = format!("{TARGET_ROOT}{}", file.path);
            self.host.write(&path, &file.contents, file.mode)?;
            if file.secret {
                self.log(format!("wrote {path} ({:o})", file.mode));
            } else {
                self.log(format!(
                    "wrote {path} ({} lines)",
                    file.contents.lines().count()
                ));
            }
        }
        Ok(())
    }

    fn lock_flake(&mut self) -> Result<()> {
        let directory = on_target(Location::standard().flake());
        self.log("Locking flake inputs".to_owned());
        self.run(Command::nix().args(["flake", "lock", &directory]))
    }

    fn nixos_install(&mut self) -> Result<()> {
        self.lock_flake()?;

        let flake = format!(
            "{}#{}",
            on_target(Location::standard().flake()),
            self.answers.hostname
        );
        let command = Command::new("nixos-install")
            .args([
                "--root",
                TARGET_ROOT,
                "--flake",
                &flake,
                "--no-root-passwd",
                "--no-channel-copy",
            ])
            .args(BINARY_CACHE.nix_options());

        self.log(format!("$ {command}"));
        self.log("Building the system; this can take a long time".to_owned());

        let report = &mut *self.report;

        self.host.run_logged(&command, &mut |line| {
            report(Event::Log(line.to_owned()));
        })?;
        Ok(())
    }

    fn hand_over(&mut self) -> Result<()> {
        let Some(source) = self
            .answers
            .restored
            .as_ref()
            .and_then(|restored| restored.pending.clone())
        else {
            return Ok(());
        };
        let user = self.answers.username.clone();
        let home = format!("/home/{user}");
        let state = format!("{home}/{HOME_STATE}");
        let pending = format!("{state}/{PENDING}");
        if !self.host.exists(&format!("{TARGET_ROOT}{home}")) {
            self.run(Command::new("install").args([
                "-d",
                "-m",
                "0700",
                &format!("{TARGET_ROOT}{home}"),
            ]))?;
        }
        self.run(Command::new("install").args([
            "-d",
            "-m",
            "0700",
            &format!("{TARGET_ROOT}{state}"),
        ]))?;
        self.run(Command::new("install").args([
            "-m",
            "0600",
            &source,
            &format!("{TARGET_ROOT}{pending}"),
        ]))?;
        let owner = format!("{user}:");
        let mut owned = vec![home.clone()];
        let mut folder = home.clone();
        for part in HOME_STATE.split('/') {
            folder = format!("{folder}/{part}");
            owned.push(folder.clone());
        }
        owned.push(pending);
        self.run(
            Command::new("nixos-enter")
                .args(["--root", TARGET_ROOT, "--", "chown", &owner])
                .args(owned),
        )?;
        self.log("Sign-ins and settings finish restoring in Settings → Backup & restore after the first login.".to_owned());
        Ok(())
    }

    fn finish(&mut self) -> Result<()> {
        self.run(Command::new("sync"))?;
        for swap in std::mem::take(&mut self.acquired.swaps) {
            self.run(Command::new("swapoff").arg(&swap))?;
        }
        self.log(format!(
            "Installation complete. Reboot; Rikka starts on tty1 as {}.",
            self.answers.username
        ));
        Ok(())
    }

    fn mkdir(&mut self, path: &str, mode: u32) -> Result<()> {
        self.log(format!("mkdir -m {mode:o} {path}"));
        self.host.mkdir(path, mode)
    }
}

fn on_target(path: &Path) -> String {
    format!("{TARGET_ROOT}{}", path.display())
}

fn type_code(layout: &Layout, partition: &Planned) -> &'static str {
    layout
        .kind(partition)
        .gpt_code()
        .expect("a partition the installer creates has a GPT type")
}
