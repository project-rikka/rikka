use std::ops::Range;
use std::os::fd::AsFd;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use rikka_nt_abi::NtStatus;
use rikka_nt_shared::Descriptor;
use rustix::fs::MemfdFlags;

use crate::access::{self, Mapping};
use crate::images::LoadedImage;
use crate::memory::{AddressSpace, Commitment, Kind, Placement, Protect, Source, View};
use crate::security::{Identity, unique_id};

#[derive(Debug)]
pub(crate) enum SectionContents {
    Image(Arc<LoadedImage>),
    Data { file: Descriptor, len: AtomicU64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Backing {
    Committed,
    Reserved,
}

#[derive(Debug)]
pub(crate) struct Section {
    contents: SectionContents,
    commitment: Option<Arc<Commitment>>,
    access: Option<access::Descriptor>,
    number: u64,
}

impl Drop for Section {
    fn drop(&mut self) {
        crate::subsystem::forget_section(self.number);
    }
}

impl Section {
    pub(super) const MAPPING: Mapping = Mapping::new([0x2_0005, 0x2_0002, 0x2_0008, 0xf_001f]);

    pub(crate) fn new(contents: SectionContents) -> Self {
        Self {
            contents,
            commitment: None,
            access: None,
            number: unique_id(),
        }
    }

    pub(crate) fn number(&self) -> u64 {
        self.number
    }

    pub(crate) fn access(&self) -> Option<&access::Descriptor> {
        self.access.as_ref()
    }

    pub(crate) fn with_access(self, access: Option<access::Descriptor>) -> Self {
        let mut section = self;
        section.access = access;
        section
    }

    pub(crate) fn allows(
        &self,
        identity: &Identity,
        granted: u32,
        wanted: u32,
    ) -> Result<(), NtStatus> {
        let mapping = Self::MAPPING;
        let missing = mapping.specific(wanted) & !mapping.specific(granted);
        match &self.access {
            Some(access) if missing != 0 => access
                .check(identity, missing, &mapping, None, None)
                .map(|_| ()),
            _ => Ok(()),
        }
    }

    pub(crate) fn anonymous(len: u64) -> Result<Self, NtStatus> {
        let file = rustix::fs::memfd_create("rikka-nt-section", MemfdFlags::CLOEXEC)
            .map_err(|_| NtStatus::INSUFFICIENT_RESOURCES)?;
        rustix::fs::ftruncate(&file, len).map_err(|_| NtStatus::SECTION_TOO_BIG)?;
        Ok(Self::new(SectionContents::Data {
            file: file.into(),
            len: len.into(),
        }))
    }

    pub(crate) fn holding(bytes: &[u8]) -> Result<Self, NtStatus> {
        let section = Self::anonymous(bytes.len() as u64)?;
        if let SectionContents::Data { file, .. } = &section.contents
            && rustix::io::pwrite(file, bytes, 0) != Ok(bytes.len())
        {
            return Err(NtStatus::INSUFFICIENT_RESOURCES);
        }
        Ok(section)
    }

    pub(crate) fn of_memory(len: u64, backing: Backing) -> Result<Self, NtStatus> {
        let mut section = Self::anonymous(len)?;
        if backing == Backing::Reserved {
            let len = len.next_multiple_of(0x1000) as usize;
            section.commitment = Some(Arc::new(Commitment::none_of(len)));
        }
        Ok(section)
    }

    pub(crate) fn backing(&self) -> Backing {
        match self.commitment {
            Some(_) => Backing::Reserved,
            None => Backing::Committed,
        }
    }

    pub(crate) fn contents(&self) -> &SectionContents {
        &self.contents
    }

    pub(crate) fn extend(&self, wanted: u64) -> Result<u64, NtStatus> {
        const NOT_EXTENDED: NtStatus = NtStatus(0xc000_0087);
        let SectionContents::Data { file, len } = &self.contents else {
            return Err(NOT_EXTENDED);
        };
        let present = rustix::fs::fstat(file).map_err(|_| NOT_EXTENDED)?.st_size as u64;
        if present < wanted {
            rustix::fs::ftruncate(file, wanted).map_err(|_| NOT_EXTENDED)?;
        }
        Ok(len.fetch_max(wanted, Ordering::AcqRel).max(wanted))
    }

    pub(crate) fn map(
        &self,
        memory: &AddressSpace,
        placement: Placement,
        offset: u64,
        len: usize,
        protect: Protect,
    ) -> Result<Range<usize>, NtStatus> {
        self.map_committing(memory, placement, offset, len, 0, protect)
    }

    pub(crate) fn map_committing(
        &self,
        memory: &AddressSpace,
        placement: Placement,
        offset: u64,
        len: usize,
        commit: usize,
        protect: Protect,
    ) -> Result<Range<usize>, NtStatus> {
        let (file, section_len) = match &self.contents {
            SectionContents::Image(image) => {
                return image.map_part(memory, placement, offset as usize, len);
            }
            SectionContents::Data { file, len } => (file, len.load(Ordering::Acquire)),
        };
        let left = section_len
            .checked_sub(offset)
            .ok_or(NtStatus::INVALID_VIEW_SIZE)?;
        let len = if len == 0 { left as usize } else { len };
        if len as u64 > left.next_multiple_of(0x1000) {
            return Err(NtStatus::INVALID_VIEW_SIZE);
        }
        let len = len.next_multiple_of(0x1000);
        if commit > len {
            return Err(NtStatus::INVALID_PARAMETER_5);
        }
        if let Some(commitment) = &self.commitment {
            let start = offset as usize;
            commitment.commit(start..start + commit.next_multiple_of(0x1000));
        }
        let view = View {
            range: 0..len,
            protect,
        };
        let source = Source {
            file: file.as_fd(),
            path: None,
            offset,
            commitment: self.commitment.as_ref(),
        };
        memory.map(len, placement, Kind::Mapped, source, protect, &[view])
    }
}
