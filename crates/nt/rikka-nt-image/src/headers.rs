use crate::read::{array, u16_at, u32_at, u64_at};
use crate::{Error, Result};

const DOS_MAGIC: [u8; 2] = *b"MZ";
const PE_OFFSET: usize = 0x3c;
const PE_MAGIC: [u8; 4] = *b"PE\0\0";
const FILE_HEADER_LEN: usize = 20;
const SECTION_HEADER_LEN: usize = 40;
const PE32: u16 = 0x10b;
const PE32_PLUS: u16 = 0x20b;
const PAGE: u32 = 0x1000;
const DIRECTORY_COUNT: usize = 16;

const SECTION_EXECUTE: u32 = 0x2000_0000;
const SECTION_READ: u32 = 0x4000_0000;
const SECTION_WRITE: u32 = 0x8000_0000;
const SECTION_SHARED: u32 = 0x1000_0000;

const RELOCATIONS_STRIPPED: u16 = 0x0001;
const DYNAMIC_BASE: u16 = 0x0040;
const NX_COMPATIBLE: u16 = 0x0100;

/// The instruction set an image is built for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Machine {
    X86,
    X64,
}

impl Machine {
    /// The value of `IMAGE_FILE_HEADER::Machine`.
    pub fn code(self) -> u16 {
        match self {
            Self::X86 => 0x014c,
            Self::X64 => 0x8664,
        }
    }

    fn from_code(code: u16) -> Result<Self> {
        match code {
            0x014c => Ok(Self::X86),
            0x8664 => Ok(Self::X64),
            other => Err(Error::Machine(other)),
        }
    }
}

/// The environment an image asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subsystem {
    Native,
    WindowsGui,
    WindowsConsole,
    Other(u16),
}

impl Subsystem {
    /// The value of `IMAGE_OPTIONAL_HEADER::Subsystem`.
    pub fn code(self) -> u16 {
        match self {
            Self::Native => 1,
            Self::WindowsGui => 2,
            Self::WindowsConsole => 3,
            Self::Other(code) => code,
        }
    }

    fn from_code(code: u16) -> Self {
        match code {
            1 => Self::Native,
            2 => Self::WindowsGui,
            3 => Self::WindowsConsole,
            other => Self::Other(other),
        }
    }
}

/// A data directory of the optional header, by its index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Directory {
    Export = 0,
    Import = 1,
    Resource = 2,
    Exception = 3,
    Security = 4,
    Relocation = 5,
    Debug = 6,
    Tls = 9,
    LoadConfig = 10,
    ComDescriptor = 14,
}

/// What a section's pages allow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Protection {
    pub read: bool,
    pub write: bool,
    pub execute: bool,
}

/// One entry of the section table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub name: [u8; 8],
    pub address: u32,
    pub size: u32,
    pub file_offset: u32,
    pub file_size: u32,
    pub protection: Protection,
    pub shared: bool,
}

impl Section {
    /// The section's length in memory, in whole pages.
    pub fn mapped_size(&self) -> u32 {
        self.size.next_multiple_of(PAGE)
    }
}

/// The headers of an image, checked for consistency.
#[derive(Clone, Debug)]
pub struct Headers {
    pub machine: Machine,
    pub timestamp: u32,
    pub characteristics: u16,
    pub code_size: u32,
    pub entry_point: u32,
    pub preferred_base: u64,
    pub section_alignment: u32,
    pub os_version: (u16, u16),
    pub subsystem_version: (u16, u16),
    pub image_size: u32,
    pub headers_size: u32,
    pub checksum: u32,
    pub subsystem: Subsystem,
    pub dll_characteristics: u16,
    pub stack_reserve: u64,
    pub stack_commit: u64,
    pub loader_flags: u32,
    pub sections: Vec<Section>,
    pub(crate) base_offset: usize,
    directories: [(u32, u32); DIRECTORY_COUNT],
    pub(crate) directories_offset: usize,
}

impl Headers {
    /// Reads the headers at the start of `bytes`, which may end after them.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if array::<2>(bytes, 0)? != DOS_MAGIC {
            return Err(Error::Signature);
        }
        let pe = u32_at(bytes, PE_OFFSET)? as usize;
        if array::<4>(bytes, pe)? != PE_MAGIC {
            return Err(Error::Signature);
        }
        let file = pe + PE_MAGIC.len();
        let machine = Machine::from_code(u16_at(bytes, file)?)?;
        let section_count = usize::from(u16_at(bytes, file + 2)?);
        let optional_len = usize::from(u16_at(bytes, file + 16)?);
        let optional = file + FILE_HEADER_LEN;
        let magic = u16_at(bytes, optional)?;
        let wide = match (magic, machine) {
            (PE32_PLUS, Machine::X64) => true,
            (PE32, Machine::X86) => false,
            _ => return Err(Error::OptionalHeader(magic)),
        };
        let word = |offset: usize| -> Result<u64> {
            if wide {
                u64_at(bytes, optional + offset)
            } else {
                u32_at(bytes, optional + offset).map(u64::from)
            }
        };
        let pair = |offset: usize| -> Result<(u16, u16)> {
            Ok((
                u16_at(bytes, optional + offset)?,
                u16_at(bytes, optional + offset + 2)?,
            ))
        };
        let base_offset = optional + if wide { 24 } else { 28 };
        let (stack_commit_at, loader_flags_at, count_at) =
            if wide { (80, 104, 108) } else { (76, 88, 92) };
        let directory_count = (u32_at(bytes, optional + count_at)? as usize).min(DIRECTORY_COUNT);
        let mut directories = [(0, 0); DIRECTORY_COUNT];
        for (index, directory) in directories.iter_mut().take(directory_count).enumerate() {
            let at = optional + count_at + 4 + index * 8;
            *directory = (u32_at(bytes, at)?, u32_at(bytes, at + 4)?);
        }
        let mut headers = Self {
            machine,
            timestamp: u32_at(bytes, file + 4)?,
            characteristics: u16_at(bytes, file + 18)?,
            code_size: u32_at(bytes, optional + 4)?,
            entry_point: u32_at(bytes, optional + 16)?,
            preferred_base: word(if wide { 24 } else { 28 })?,
            section_alignment: u32_at(bytes, optional + 32)?,
            os_version: pair(40)?,
            subsystem_version: pair(48)?,
            image_size: u32_at(bytes, optional + 56)?,
            headers_size: u32_at(bytes, optional + 60)?,
            checksum: u32_at(bytes, optional + 64)?,
            subsystem: Subsystem::from_code(u16_at(bytes, optional + 68)?),
            dll_characteristics: u16_at(bytes, optional + 70)?,
            stack_reserve: word(72)?,
            stack_commit: word(stack_commit_at)?,
            loader_flags: u32_at(bytes, optional + loader_flags_at)?,
            sections: Vec::with_capacity(section_count),
            base_offset,
            directories,
            directories_offset: optional + count_at + 4,
        };
        if headers.section_alignment < PAGE || !headers.section_alignment.is_power_of_two() {
            return Err(Error::Alignment);
        }
        let table = optional + optional_len;
        for index in 0..section_count {
            let section = parse_section(bytes, table + index * SECTION_HEADER_LEN)?;
            let end = section
                .address
                .checked_add(section.size)
                .ok_or(Error::SectionBounds)?;
            if section.address % PAGE != 0 || end > headers.image_size.next_multiple_of(PAGE) {
                return Err(Error::SectionBounds);
            }
            headers.sections.push(section);
        }
        if headers.headers_size > headers.image_size {
            return Err(Error::SectionBounds);
        }
        Ok(headers)
    }

    /// The address and length of a directory, when the image has it.
    pub fn directory(&self, directory: Directory) -> Option<(u32, u32)> {
        Some(self.directories[directory as usize]).filter(|&(address, _)| address != 0)
    }

    pub(crate) fn set_directory(&mut self, directory: Directory, place: (u32, u32)) {
        self.directories[directory as usize] = place;
    }

    /// Whether the image allows being loaded away from its preferred base.
    pub fn is_relocatable(&self) -> bool {
        self.characteristics & RELOCATIONS_STRIPPED == 0
    }

    /// Whether the image asks for a base chosen by the system.
    pub fn wants_dynamic_base(&self) -> bool {
        self.is_relocatable() && self.dll_characteristics & DYNAMIC_BASE != 0
    }

    /// Whether a program of this image keeps pages of data from running, as
    /// Windows does unless a 32-bit program does not say it can live with it.
    pub fn prevents_data_execution(&self) -> bool {
        self.machine != Machine::X86 || self.dll_characteristics & NX_COMPATIBLE != 0
    }

    /// Whether the image has anything to run. Programs of any machine may load
    /// one that has not, such as a library of resources.
    pub fn contains_code(&self) -> bool {
        self.code_size != 0 || self.entry_point != 0
    }

    /// The length of the mapped image, in whole pages.
    pub fn mapped_size(&self) -> usize {
        self.image_size.next_multiple_of(PAGE) as usize
    }
}

fn parse_section(bytes: &[u8], at: usize) -> Result<Section> {
    let virtual_size = u32_at(bytes, at + 8)?;
    let file_size = u32_at(bytes, at + 16)?;
    let flags = u32_at(bytes, at + 36)?;
    Ok(Section {
        name: array(bytes, at)?,
        address: u32_at(bytes, at + 12)?,
        size: if virtual_size == 0 {
            file_size
        } else {
            virtual_size
        },
        file_offset: u32_at(bytes, at + 20)?,
        file_size,
        protection: Protection {
            read: flags & SECTION_READ != 0,
            write: flags & SECTION_WRITE != 0,
            execute: flags & SECTION_EXECUTE != 0,
        },
        shared: flags & SECTION_SHARED != 0,
    })
}
