use std::path::{Path, PathBuf};
use std::process::Stdio;

use anyhow::{Context, Result, bail};

use crate::release::flake_at;
use crate::{host, nix};

const PACKAGE: &str = "iso";

const IMAGES: &str = "iso";

const EXTENSION: &str = "iso";

const GITHUB_ASSET_LIMIT: u64 = 2 * 1024 * 1024 * 1024;

pub(super) fn build(workspace: &Path, commit: &str, into: &Path) -> Result<[PathBuf; 2]> {
    let flake = flake_at(workspace, commit);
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
        format!(
            "{}  {}\n",
            host::sha256_file(&copied)?,
            name.to_string_lossy()
        ),
    )?;
    Ok([copied, checksum])
}

fn single_image(images: &Path) -> Result<PathBuf> {
    let found: Vec<PathBuf> = host::entries(images)?
        .into_iter()
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == EXTENSION)
        })
        .collect();
    match found.as_slice() {
        [image] => Ok(image.clone()),
        _ => bail!(
            "expected one image in {}, found {}",
            images.display(),
            found.len()
        ),
    }
}
