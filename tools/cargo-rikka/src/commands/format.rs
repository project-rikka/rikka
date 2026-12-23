use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

use super::Workshop;
use crate::tree::Digest;

const PER_PROCESS: usize = 64;

pub(crate) fn format(shop: &Workshop, check: bool) -> Result<bool> {
    let rustfmt = shop.toolchain.program("rustfmt");
    let store = shop.executor.store();
    let key = format!(
        "formatted-{}",
        &blake3::hash(rustfmt.as_os_str().as_encoded_bytes()).to_hex()[..16]
    );
    let known: BTreeSet<String> = store
        .plan(&key)
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .map(|text| text.lines().map(str::to_owned).collect())
        .unwrap_or_default();

    let mut files = Vec::new();
    let mut digests = BTreeSet::new();
    for path in rust_files(shop)? {
        let digest = Digest::of_file(&path)?.hash();
        if !known.contains(&digest) {
            files.push(path);
        }
        digests.insert(digest);
    }
    if files.is_empty() {
        return Ok(true);
    }

    let share = files
        .len()
        .div_ceil(std::thread::available_parallelism().map_or(1, usize::from))
        .clamp(1, PER_PROCESS);
    let next = std::sync::Mutex::new(files.chunks(share));
    let listed = std::sync::Mutex::new(Vec::new());
    let failed = std::sync::atomic::AtomicBool::new(false);
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    std::thread::scope(|scope| -> Result<()> {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| -> Result<()> {
                    loop {
                        let chunk = next.lock().expect("no worker panics").next();
                        let Some(chunk) = chunk else {
                            return Ok(());
                        };
                        let mut command = Command::new(&rustfmt);
                        command
                            .args(["--edition", "2024", "--config", "skip_children=true"])
                            .args(["--unstable-features", "--files-with-diff"]);
                        if check {
                            command.arg("--check");
                        }
                        let output = command
                            .args(chunk)
                            .stdin(Stdio::null())
                            .stderr(Stdio::inherit())
                            .output()
                            .context("failed to start rustfmt")?;
                        let changed = String::from_utf8_lossy(&output.stdout);
                        let changed: Vec<PathBuf> = changed.lines().map(PathBuf::from).collect();
                        if !output.status.success() && changed.is_empty() {
                            failed.store(true, std::sync::atomic::Ordering::Relaxed);
                        }
                        listed.lock().expect("no worker panics").extend(changed);
                    }
                })
            })
            .collect();
        for worker in workers {
            worker.join().expect("no worker panics")?;
        }
        Ok(())
    })?;
    if failed.into_inner() {
        bail!("rustfmt failed");
    }
    let mut listed = listed.into_inner().expect("no worker panics");
    listed.sort();
    for path in &listed {
        let shown = path.strip_prefix(&shop.root).unwrap_or(path);
        match check {
            true => eprintln!("error: {} is not formatted", shown.display()),
            false => println!("formatted {}", shown.display()),
        }
        if check {
            digests.remove(&Digest::of_file(path)?.hash());
        } else {
            digests.insert(Digest::of_file(path)?.hash());
        }
    }
    store.remember_plan(
        &key,
        digests
            .into_iter()
            .collect::<Vec<_>>()
            .join("\n")
            .as_bytes(),
    )?;
    Ok(!check || listed.is_empty())
}

fn rust_files(shop: &Workshop) -> Result<Vec<PathBuf>> {
    let output = Command::new("git")
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .args(["--", "*.rs"])
        .current_dir(&shop.root)
        .output()
        .context("failed to start git")?;
    if !output.status.success() {
        bail!(
            "git failed to list the sources:\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let listed = String::from_utf8(output.stdout).context("a source's path is not UTF-8")?;
    Ok(listed
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(|path| shop.root.join(path))
        .filter(|path| path.exists())
        .collect())
}
