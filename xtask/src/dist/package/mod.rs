mod archive;
mod entries;
mod imports;
mod system;

use std::path::Path;

use anyhow::Result;

pub(crate) use entries::Entries;

pub(crate) fn pack(objdump: &Path, entries: &Entries, output: &Path) -> Result<()> {
    imports::check(objdump, entries)?;
    archive::write(entries, output)
}
