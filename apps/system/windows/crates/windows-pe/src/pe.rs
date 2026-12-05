use std::borrow::Cow;

use crate::bytes::{slice_at, u16_at, u32_at};
use crate::error::{Error, Result};
use crate::installer::InstallerKind;
use crate::resources::Resources;

const DOS_MAGIC: &[u8] = b"MZ";
const PE_SIGNATURE: &[u8] = b"PE\0\0";
const LFANEW_OFFSET: usize = 0x3c;
const COFF_HEADER: usize = 20;
const SECTION_HEADER: usize = 40;
const MAX_SECTIONS: u16 = 96;
const MAX_DIRECTORIES: usize = 16;
const DIRECTORY_ENTRY: usize = 8;

const PE32_MAGIC: u16 = 0x10b;
const PE32_PLUS_MAGIC: u16 = 0x20b;
const PE32_SUBSYSTEM: usize = 68;
const PE32_DIRECTORIES: usize = 92;
const PE32_PLUS_DIRECTORIES: usize = 108;
const SIZE_OF_HEADERS: usize = 60;
const SUBSYSTEM_END: usize = 72;

const MACHINE_X86: u16 = 0x14c;
const MACHINE_X86_64: u16 = 0x8664;
const MACHINE_ARM64: u16 = 0xaa64;

const SUBSYSTEM_NATIVE: u16 = 1;
const SUBSYSTEM_GUI: u16 = 2;
const SUBSYSTEM_CONSOLE: u16 = 3;

const FILE_EXECUTABLE_IMAGE: u16 = 0x0002;
const FILE_DLL: u16 = 0x2000;

const SECTION_CODE: u32 = 0x0000_0020;
const SECTION_EXECUTE: u32 = 0x2000_0000;

const DIRECTORY_RESOURCE: usize = 2;
const DIRECTORY_SECURITY: usize = 4;
const DIRECTORY_CLR: usize = 14;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Machine {
    X86,
    X86_64,
    Arm64,
    Other(u16),
}

impl From<u16> for Machine {
    fn from(value: u16) -> Machine {
        match value {
            MACHINE_X86 => Machine::X86,
            MACHINE_X86_64 => Machine::X86_64,
            MACHINE_ARM64 => Machine::Arm64,
            other => Machine::Other(other),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Format {
    Pe32,
    Pe32Plus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Subsystem {
    Native,
    WindowsGui,
    WindowsConsole,
    Other(u16),
}

impl From<u16> for Subsystem {
    fn from(value: u16) -> Subsystem {
        match value {
            SUBSYSTEM_NATIVE => Subsystem::Native,
            SUBSYSTEM_GUI => Subsystem::WindowsGui,
            SUBSYSTEM_CONSOLE => Subsystem::WindowsConsole,
            other => Subsystem::Other(other),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Characteristics(pub u16);

impl Characteristics {
    #[must_use]
    pub fn is_dll(self) -> bool {
        self.0 & FILE_DLL != 0
    }

    #[must_use]
    pub fn is_executable_image(self) -> bool {
        self.0 & FILE_EXECUTABLE_IMAGE != 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Section {
    pub name: [u8; 8],
    pub virtual_size: u32,
    pub virtual_address: u32,
    pub raw_size: u32,
    pub raw_offset: u32,
    pub characteristics: u32,
}

impl Section {
    #[must_use]
    pub fn name(&self) -> Cow<'_, str> {
        let end = self.name.iter().position(|byte| *byte == 0).unwrap_or(8);
        String::from_utf8_lossy(&self.name[..end])
    }

    #[must_use]
    pub fn is_executable(&self) -> bool {
        self.characteristics & (SECTION_CODE | SECTION_EXECUTE) != 0
    }

    fn mapped_length(&self) -> usize {
        match self.virtual_size {
            0 => self.raw_size as usize,
            virtual_size => virtual_size.min(self.raw_size) as usize,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Overlay<'a> {
    pub offset: usize,
    pub data: &'a [u8],
}

#[derive(Clone, Copy, Debug, Default)]
struct Directory {
    rva: u32,
    size: u32,
}

impl Directory {
    fn is_present(self) -> bool {
        self.rva != 0 && self.size != 0
    }
}

#[derive(Clone, Debug)]
pub struct Pe<'a> {
    data: &'a [u8],
    machine: Machine,
    format: Format,
    subsystem: Subsystem,
    characteristics: Characteristics,
    size_of_headers: usize,
    directories: [Directory; MAX_DIRECTORIES],
    sections: Vec<Section>,
}

impl<'a> Pe<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Pe<'a>> {
        if !data.starts_with(DOS_MAGIC) {
            return Err(Error::NotPe);
        }
        let header =
            u32_at(data, LFANEW_OFFSET).ok_or(Error::Truncated { what: "DOS header" })? as usize;
        if slice_at(data, header, PE_SIGNATURE.len()) != Some(PE_SIGNATURE) {
            return Err(Error::PeSignature);
        }
        let coff = header + PE_SIGNATURE.len();
        let truncated = |what| Error::Truncated { what };
        let machine = u16_at(data, coff).ok_or(truncated("COFF header"))?;
        let section_count = u16_at(data, coff + 2).ok_or(truncated("COFF header"))?;
        let optional_size = u16_at(data, coff + 16).ok_or(truncated("COFF header"))? as usize;
        let characteristics = u16_at(data, coff + 18).ok_or(truncated("COFF header"))?;
        let optional = coff + COFF_HEADER;
        let magic = u16_at(data, optional).ok_or(truncated("optional header"))?;
        let (format, directories_count_at) = match magic {
            PE32_MAGIC => (Format::Pe32, PE32_DIRECTORIES),
            PE32_PLUS_MAGIC => (Format::Pe32Plus, PE32_PLUS_DIRECTORIES),
            magic => return Err(Error::OptionalHeader { magic }),
        };
        if optional_size < SUBSYSTEM_END {
            return Err(truncated("optional header"));
        }
        let optional_bytes =
            slice_at(data, optional, optional_size).ok_or(truncated("optional header"))?;
        let subsystem =
            u16_at(optional_bytes, PE32_SUBSYSTEM).ok_or(truncated("optional header"))?;
        let size_of_headers = u32_at(optional_bytes, SIZE_OF_HEADERS).unwrap_or(0) as usize;
        let directories = read_directories(optional_bytes, directories_count_at);
        if section_count > MAX_SECTIONS {
            return Err(Error::Sections {
                count: section_count,
            });
        }
        let table = optional + optional_size;
        let table_bytes = slice_at(data, table, usize::from(section_count) * SECTION_HEADER)
            .ok_or(truncated("section table"))?;
        let sections = table_bytes
            .as_chunks::<SECTION_HEADER>()
            .0
            .iter()
            .map(read_section)
            .collect();
        Ok(Pe {
            data,
            machine: Machine::from(machine),
            format,
            subsystem: Subsystem::from(subsystem),
            characteristics: Characteristics(characteristics),
            size_of_headers,
            directories,
            sections,
        })
    }

    #[must_use]
    pub fn machine(&self) -> Machine {
        self.machine
    }

    #[must_use]
    pub fn format(&self) -> Format {
        self.format
    }

    #[must_use]
    pub fn subsystem(&self) -> Subsystem {
        self.subsystem
    }

    #[must_use]
    pub fn characteristics(&self) -> Characteristics {
        self.characteristics
    }

    #[must_use]
    pub fn is_dll(&self) -> bool {
        self.characteristics.is_dll()
    }

    #[must_use]
    pub fn is_dotnet(&self) -> bool {
        self.directories[DIRECTORY_CLR].is_present()
    }

    #[must_use]
    pub fn sections(&self) -> &[Section] {
        &self.sections
    }

    #[must_use]
    pub fn section(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|section| section.name() == name)
    }

    #[must_use]
    pub fn section_data(&self, section: &Section) -> &'a [u8] {
        slice_from(
            self.data,
            section.raw_offset as usize,
            section.raw_size as usize,
        )
    }

    #[must_use]
    pub fn overlay(&self) -> Option<Overlay<'a>> {
        let start = self
            .sections
            .iter()
            .filter(|section| section.raw_size != 0)
            .map(|section| (section.raw_offset as usize).saturating_add(section.raw_size as usize))
            .max()
            .unwrap_or(self.size_of_headers);
        if start >= self.data.len() {
            return None;
        }
        let end = self
            .certificate_offset()
            .filter(|offset| (start..=self.data.len()).contains(offset))
            .unwrap_or(self.data.len());
        (end > start).then(|| Overlay {
            offset: start,
            data: &self.data[start..end],
        })
    }

    pub fn resources(&self) -> Result<Resources<'a>> {
        let directory = self.directories[DIRECTORY_RESOURCE];
        if !directory.is_present() {
            return Ok(Resources::default());
        }
        let base = self.bytes_at(directory.rva).ok_or(Error::ResourceBounds)?;
        Resources::walk(self, base)
    }

    #[must_use]
    pub fn installer(&self) -> InstallerKind {
        InstallerKind::of_pe(self)
    }

    pub(crate) fn bytes_at(&self, rva: u32) -> Option<&'a [u8]> {
        let mapped = self.sections.iter().find_map(|section| {
            let inside = rva.checked_sub(section.virtual_address)? as usize;
            let data = self.section_data(section);
            let data = &data[..data.len().min(section.mapped_length())];
            data.get(inside..)
        });
        mapped.filter(|bytes| !bytes.is_empty()).or_else(|| {
            let headers = self.data.get(..self.size_of_headers.min(self.data.len()))?;
            headers.get(rva as usize..)
        })
    }

    fn certificate_offset(&self) -> Option<usize> {
        let directory = self.directories[DIRECTORY_SECURITY];
        directory.is_present().then_some(directory.rva as usize)
    }
}

fn slice_from(data: &[u8], offset: usize, length: usize) -> &[u8] {
    let rest = data.get(offset..).unwrap_or_default();
    &rest[..rest.len().min(length)]
}

fn read_directories(optional: &[u8], count_at: usize) -> [Directory; MAX_DIRECTORIES] {
    let mut directories = [Directory::default(); MAX_DIRECTORIES];
    let Some(declared) = u32_at(optional, count_at) else {
        return directories;
    };
    let first = count_at + 4;
    let fitting = optional.len().saturating_sub(first) / DIRECTORY_ENTRY;
    let count = (declared as usize).min(MAX_DIRECTORIES).min(fitting);
    for (index, directory) in directories.iter_mut().enumerate().take(count) {
        let at = first + index * DIRECTORY_ENTRY;
        *directory = Directory {
            rva: u32_at(optional, at).unwrap_or(0),
            size: u32_at(optional, at + 4).unwrap_or(0),
        };
    }
    directories
}

fn read_section(bytes: &[u8; SECTION_HEADER]) -> Section {
    let field = |at| u32_at(bytes, at).unwrap_or(0);
    let mut name = [0; 8];
    name.copy_from_slice(&bytes[..8]);
    Section {
        name,
        virtual_size: field(8),
        virtual_address: field(12),
        raw_size: field(16),
        raw_offset: field(20),
        characteristics: field(36),
    }
}
