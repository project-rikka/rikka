use std::io::Write;

use flate2::Compression;
use flate2::write::GzEncoder;
use rikka_model_core::Result;

use crate::asset::Guid;

const FILE_MODE: u32 = 0o644;

/// A file of a Unity project with the settings Unity keeps beside it.
#[derive(Clone, Debug)]
pub struct UnityAsset {
    pub guid: Guid,
    /// Where the file goes in the project, starting with `Assets/`.
    pub path: String,
    pub meta: String,
    pub bytes: Vec<u8>,
}

/// Writes a `.unitypackage`. The same assets always give the same bytes.
pub struct UnityPackageWriter<W: Write> {
    archive: tar::Builder<GzEncoder<W>>,
}

impl<W: Write> std::fmt::Debug for UnityPackageWriter<W> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UnityPackageWriter").finish_non_exhaustive()
    }
}

impl<W: Write> UnityPackageWriter<W> {
    pub fn new(out: W) -> UnityPackageWriter<W> {
        UnityPackageWriter {
            archive: tar::Builder::new(GzEncoder::new(out, Compression::default())),
        }
    }

    pub fn add(&mut self, asset: &UnityAsset) -> Result<()> {
        for (part, bytes) in [
            ("asset", asset.bytes.as_slice()),
            ("asset.meta", asset.meta.as_bytes()),
            ("pathname", asset.path.as_bytes()),
        ] {
            let mut header = tar::Header::new_gnu();
            header.set_size(bytes.len() as u64);
            header.set_mode(FILE_MODE);
            self.archive
                .append_data(&mut header, format!("{}/{part}", asset.guid), bytes)?;
        }
        Ok(())
    }

    pub fn finish(self) -> Result<W> {
        Ok(self.archive.into_inner()?.finish()?)
    }
}
