use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};

use crate::{host, nix};

const PACKAGE: &str = "iso";

const IMAGES: &str = "iso";

const EXTENSION: &str = "iso";

const GITHUB_ASSET_LIMIT: u64 = 2 * 1024 * 1024 * 1024;

const CHUNK: usize = 1 << 20;

pub(super) fn build(workspace: &Path, commit: &str, into: &Path) -> Result<[PathBuf; 2]> {
    let flake = format!("git+file://{}?rev={commit}", workspace.display());
    println!("building the live medium of {commit}");
    let built = host::output(
        nix::command()?
            .args(["build", "--no-link", "--print-out-paths"])
            .arg(format!("{flake}#{PACKAGE}"))
            .stderr(Stdio::inherit()),
    )?;
    let images = PathBuf::from(built.trim()).join(IMAGES);
    let image = single_image(&images)?;
    let name = image
        .file_name()
        .with_context(|| format!("{} has no file name", image.display()))?
        .to_owned();
    let size = std::fs::metadata(&image)
        .with_context(|| format!("failed to read {}", image.display()))?
        .len();
    if size > GITHUB_ASSET_LIMIT {
        bail!(
            "{} is {size} bytes; a GitHub release asset holds at most {GITHUB_ASSET_LIMIT}",
            image.display()
        );
    }
    let copied = into.join(&name);
    host::copy(&image, &copied)?;
    let checksum = into.join(format!("{}.sha256", name.to_string_lossy()));
    host::write(
        &checksum,
        format!("{}  {}\n", sha256(&copied)?, name.to_string_lossy()),
    )?;
    Ok([copied, checksum])
}

fn single_image(images: &Path) -> Result<PathBuf> {
    let mut found = Vec::new();
    for entry in
        std::fs::read_dir(images).with_context(|| format!("failed to list {}", images.display()))?
    {
        let path = entry
            .with_context(|| format!("failed to list {}", images.display()))?
            .path();
        if path
            .extension()
            .is_some_and(|extension| extension == EXTENSION)
        {
            found.push(path);
        }
    }
    match found.as_slice() {
        [image] => Ok(image.clone()),
        _ => bail!(
            "expected one image in {}, found {}",
            images.display(),
            found.len()
        ),
    }
}

fn sha256(path: &Path) -> Result<String> {
    let mut reader = BufReader::new(
        File::open(path).with_context(|| format!("failed to open {}", path.display()))?,
    );
    let mut digest = Sha256::new();
    let mut buffer = vec![0; CHUNK];
    loop {
        let read = reader
            .read(&mut buffer)
            .with_context(|| format!("failed to read {}", path.display()))?;
        if read == 0 {
            break;
        }
        digest.update(&buffer[..read]);
    }
    Ok(rikka_types::hex::encode(digest.finalize()))
}
