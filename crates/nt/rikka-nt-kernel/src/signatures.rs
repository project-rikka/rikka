use std::fs;
use std::os::fd::AsFd;
use std::path::Path;

use rikka_nt_abi::NtStatus;
use rikka_nt_signature::{
    Digests, Error, Result, Roots, Signer, SigningLevel, check_carried, check_listed,
};
use rustix::fs::fstat;

use crate::files::marks;
use crate::session::Session;
use crate::text::from_utf16_bytes;

const CATALOGS: &str = "Windows\\System32\\CatRoot\\{F750E6C3-38EE-11D1-85E5-00C04FC295EE}";

fn find_in_catalogs(digests: &Digests<'_>, roots: &Roots) -> Result<Signer> {
    let volume = &Session::current().volume;
    let folder = volume.resolve(CATALOGS);
    let layers = volume.layers();
    let catalogs = layers
        .entries(&folder)
        .inspect_err(|error| tracing::warn!("failed to list catalogs: {error}"))
        .unwrap_or_default();
    let mut failure = Error::NotSigned;
    for catalog in catalogs {
        let path = folder.join(catalog.name);
        let bytes = match fs::read(layers.actual(&path)) {
            Ok(bytes) => bytes,
            Err(error) => {
                tracing::warn!("failed to read catalog {}: {error}", path.display());
                continue;
            }
        };
        match check_listed(digests, &bytes, roots) {
            Ok(signer) => return Ok(signer),
            Err(Error::NotSigned) => {}
            Err(error) => failure = error,
        }
    }
    Err(failure)
}

fn signer_of(file: &[u8], roots: &Roots) -> Result<Signer> {
    let digests = Digests::of(file)?;
    match check_carried(&digests, roots) {
        Err(Error::NotSigned) => find_in_catalogs(&digests, roots),
        checked => checked,
    }
}

pub(crate) fn are_checked() -> bool {
    const CONTROL: &str = "\\Registry\\Machine\\System\\CurrentControlSet\\Control";
    const OPTIONS: &str = "SystemStartOptions";
    const UNCHECKED: &str = "NOINTEGRITYCHECKS";
    let control = Session::current().registry.open(None, CONTROL);
    let options = control.ok().and_then(|control| control.value(OPTIONS));
    let options = options.and_then(|options| from_utf16_bytes(&options.data).ok());
    !options.is_some_and(|options| options.to_ascii_uppercase().contains(UNCHECKED))
}

pub(crate) fn check_driver(path: &Path, file: &[u8]) -> std::result::Result<(), NtStatus> {
    if !are_checked() {
        return Ok(());
    }
    match signer_of(file, &Roots::of_drivers()) {
        Ok(Signer { name, .. }) => {
            tracing::debug!(signer = name, "driver is signed");
            Ok(())
        }
        Err(error) => {
            tracing::warn!("driver {} is refused: {error}", path.display());
            Err(NtStatus::INVALID_IMAGE_HASH)
        }
    }
}

pub(crate) fn level_of(path: &Path) -> std::result::Result<SigningLevel, NtStatus> {
    let volume = &Session::current().volume;
    if volume.provides(path) {
        return Ok(SigningLevel::WindowsCore);
    }
    let file =
        fs::read(volume.layers().actual(path)).map_err(|_| NtStatus::OBJECT_NAME_NOT_FOUND)?;
    match signer_of(&file, &Roots::of_programs()) {
        Ok(signer) => Ok(signer.level),
        Err(error) => {
            tracing::debug!("{} is not trusted: {error}", path.display());
            Err(NtStatus::INVALID_IMAGE_HASH)
        }
    }
}

fn is_as_installed(path: &Path) -> bool {
    Session::current().volume.layers().is_unchanged(path)
}

pub(crate) fn expect_level(path: &Path, wanted: SigningLevel) -> std::result::Result<(), NtStatus> {
    if wanted <= SigningLevel::Windows && is_as_installed(path) {
        return Ok(());
    }
    if level_of(path)? >= wanted {
        Ok(())
    } else {
        Err(NtStatus::INVALID_IMAGE_HASH)
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct KnownLevel {
    pub(crate) level: SigningLevel,
    pub(crate) flags: u32,
}

const KNOWN_LEVEL: &str = "user.rikka.nt.signing";

fn version_of(file: impl AsFd) -> Option<[u8; 24]> {
    let stat = fstat(file).ok()?;
    let mut version = [0; 24];
    let parts = [
        stat.st_size as u64,
        stat.st_mtime as u64,
        stat.st_mtime_nsec as u64,
    ];
    version.copy_from_slice(parts.map(u64::to_le_bytes).as_flattened());
    Some(version)
}

impl KnownLevel {
    pub(crate) fn of(file: impl AsFd, path: &Path) -> Option<Self> {
        if is_as_installed(path) {
            return Some(Self {
                level: SigningLevel::Windows,
                flags: 0,
            });
        }
        let kept = marks::get(&file, KNOWN_LEVEL)?;
        let (version, rest) = kept.split_first_chunk()?;
        let (flags, rest) = rest.split_first_chunk()?;
        let [level] = rest else {
            return None;
        };
        let is_current = version_of(file).is_some_and(|current| current == *version);
        is_current.then_some(Self {
            level: SigningLevel::from_number(*level)?,
            flags: u32::from_le_bytes(*flags),
        })
    }

    pub(crate) fn keep(self, file: impl AsFd, path: &Path) -> std::result::Result<(), NtStatus> {
        if is_as_installed(path) {
            return Ok(());
        }
        let mut kept = version_of(&file).ok_or(NtStatus::UNSUCCESSFUL)?.to_vec();
        kept.extend(self.flags.to_le_bytes());
        kept.push(self.level.number());
        marks::set(&file, KNOWN_LEVEL, &kept)
    }
}
