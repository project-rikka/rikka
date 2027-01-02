use sha1::Sha1;
use sha2::{Digest, Sha256};

use crate::certificate::Algorithm;
use crate::element::{Elements, tag};
use crate::{Error, Result};

/// The digests of a file by which signatures name it.
#[derive(Clone, Debug)]
pub struct Digests<'a> {
    sha1: [u8; 20],
    sha256: [u8; 32],
    certificates: &'a [u8],
}

fn half(bytes: &[u8], at: usize) -> Result<usize> {
    let found = bytes.get(at..).and_then(<[u8]>::first_chunk);
    let found = found.ok_or(Error::NoImage)?;
    Ok(u32::from_le_bytes(*found) as usize)
}

fn holds(whole: &[u8], part: &[u8]) -> bool {
    whole.windows(part.len()).any(|window| window == part)
}

impl<'a> Digests<'a> {
    /// Reads the file of a driver, program or library.
    ///
    /// # Errors
    ///
    /// Fails when the file is no image of a program.
    pub fn of(file: &'a [u8]) -> Result<Self> {
        const HEADERS_AT: usize = 0x3c;
        const CHECKSUM_AT: usize = 0x18 + 0x40;
        const NARROW_CERTIFICATES_AT: usize = 0x18 + 0x60 + 4 * 8;
        const WIDE_CERTIFICATES_AT: usize = 0x18 + 0x70 + 4 * 8;
        const SIGNATURE: &[u8] = b"PE\0\0";
        const NARROW: [u8; 2] = [0x0b, 0x01];
        const WIDE: [u8; 2] = [0x0b, 0x02];
        let headers = half(file, HEADERS_AT)?;
        let at = |place: usize| headers.checked_add(place).ok_or(Error::NoImage);
        let has = |place: usize, wanted: &[u8]| -> Result<bool> {
            let found = file.get(at(place)?..).unwrap_or_default();
            Ok(found.starts_with(wanted))
        };
        let certificates_at = match (has(0x18, &WIDE)?, has(0x18, &NARROW)?) {
            _ if !has(0, SIGNATURE)? => return Err(Error::NoImage),
            (true, _) => WIDE_CERTIFICATES_AT,
            (_, true) => NARROW_CERTIFICATES_AT,
            _ => return Err(Error::NoImage),
        };
        let (checksum, entry) = (at(CHECKSUM_AT)?, at(certificates_at)?);
        let (start, len) = (half(file, entry)?, half(file, entry + 4)?);
        let end = if len == 0 { file.len() } else { start };
        let certificates = if len == 0 {
            &[]
        } else {
            let table = file.get(start..).and_then(|rest| rest.get(..len));
            table.ok_or(Error::Damaged)?
        };
        let parts = [0..checksum, checksum + 4..entry, entry + 8..end];
        let (mut sha1, mut sha256) = (Sha1::new(), Sha256::new());
        for part in parts {
            let part = file.get(part).ok_or(Error::NoImage)?;
            sha1.update(part);
            sha256.update(part);
        }
        Ok(Self {
            sha1: sha1.finalize().into(),
            sha256: sha256.finalize().into(),
            certificates,
        })
    }

    pub(crate) fn signatures(&self) -> Vec<&'a [u8]> {
        const HEAD_LEN: usize = 8;
        const SIGNED_DATA: [u8; 2] = [2, 0];
        const STEP: usize = 8;
        let mut found = Vec::new();
        let mut rest = self.certificates;
        while let Ok(len) = half(rest, 0) {
            let Some(entry) = rest.get(..len).filter(|entry| entry.len() > HEAD_LEN) else {
                break;
            };
            if entry[6..HEAD_LEN] == SIGNED_DATA {
                found.push(&entry[HEAD_LEN..]);
            }
            rest = rest.get(len.next_multiple_of(STEP)..).unwrap_or_default();
        }
        found
    }

    pub(crate) fn are_told_by(&self, content: Elements<'_>) -> Result<()> {
        let mut content = content;
        content.expect(tag::SEQUENCE)?;
        let mut told = content.expect(tag::SEQUENCE)?.inside();
        let (algorithm, _) = told.expect(tag::SEQUENCE)?.named()?;
        let digest = told.expect(tag::OCTETS)?.body;
        let own = match Algorithm::of_digest(algorithm)? {
            Algorithm::Sha1 => &self.sha1[..],
            Algorithm::Sha256 => &self.sha256[..],
            Algorithm::Sha384 | Algorithm::Sha512 => return Err(Error::Damaged),
        };
        if own == digest {
            Ok(())
        } else {
            Err(Error::Changed)
        }
    }

    pub(crate) fn are_in(&self, catalog: &[u8]) -> bool {
        holds(catalog, &self.sha256) || holds(catalog, &self.sha1)
    }

    pub(crate) fn are_listed_in(&self, content: Elements<'_>) -> bool {
        let lists = content.filter(|element| element.tag == tag::SEQUENCE);
        let entries = lists.flat_map(|list| list.inside());
        let entries = entries.filter(|entry| entry.tag == tag::SEQUENCE);
        entries
            .flat_map(|entry| entry.inside().skip(1))
            .any(|attributes| self.are_in(attributes.whole))
    }
}
