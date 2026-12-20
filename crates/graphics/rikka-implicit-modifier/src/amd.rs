use std::os::fd::BorrowedFd;

use rustix::ioctl::{Opcode, Setter, Updater, ioctl, opcode};

use crate::drm::{COMMAND_BASE, GROUP, Handle, failed};
use crate::{Error, LINEAR, Unsupported, vendor_modifier};

const AMD: u64 = vendor_modifier(0x02, 0);

const TILE_VERSION_GFX6: u64 = 0;
const TILE_VERSION_GFX9: u64 = 1;
const TILE_VERSION_GFX10: u64 = 2;
const TILE_VERSION_GFX10_RBPLUS: u64 = 3;
const TILE_VERSION_GFX11: u64 = 4;
const TILE_VERSION_GFX12: u64 = 5;

const MOD_TILE_VERSION: u32 = 0;
const MOD_TILE: u32 = 8;
const MOD_DCC: u32 = 13;
const MOD_MICROTILE: u32 = 14;
const MOD_PIPE_CONFIG: u32 = 17;
const MOD_DCC_MAX_COMPRESSED_BLOCK: u32 = 18;
const MOD_PIPE_XOR_BITS: u32 = 21;
const MOD_TILE_SPLIT: u32 = 22;
const MOD_BANK_XOR_BITS: u32 = 24;
const MOD_BANK_WIDTH: u32 = 25;
const MOD_PACKERS: u32 = 27;
const MOD_BANK_HEIGHT: u32 = 27;
const MOD_MACRO_TILE_ASPECT: u32 = 29;
const MOD_NUM_BANKS: u32 = 31;

const ARRAY_MODE: Field = Field::new(0, 0xf);
const PIPE_CONFIG: Field = Field::new(4, 0x1f);
const TILE_SPLIT: Field = Field::new(9, 0x7);
const MICRO_TILE_MODE: Field = Field::new(12, 0x7);
const BANK_WIDTH: Field = Field::new(15, 0x3);
const BANK_HEIGHT: Field = Field::new(17, 0x3);
const MACRO_TILE_ASPECT: Field = Field::new(19, 0x3);
const NUM_BANKS: Field = Field::new(21, 0x3);
const SWIZZLE_MODE: Field = Field::new(0, 0x1f);
const DCC_OFFSET_256B: Field = Field::new(5, 0xff_ffff);
const GFX12_SWIZZLE_MODE: Field = Field::new(0, 0x7);
const GFX12_DCC_MAX_COMPRESSED_BLOCK: Field = Field::new(3, 0x3);

const ADDR_PIPES: Field = Field::new(0, 0x7);
const ADDR_PACKERS: Field = Field::new(8, 0x7);
const ADDR_BANKS: Field = Field::new(12, 0x7);
const ADDR_SHADER_ENGINES: Field = Field::new(19, 0x3);

const ARRAY_LINEAR_GENERAL: u32 = 0;
const ARRAY_LINEAR_ALIGNED: u32 = 1;
const ARRAY_1D_TILED_THIN1: u32 = 2;
const ARRAY_2D_TILED_THIN1: u32 = 4;

const DISPLAY_TEXEL_BYTES: u32 = 4;

const INFO_HW_IP_INFO: u32 = 0x02;
const INFO_READ_MMR_REG: u32 = 0x15;
const HW_IP_GFX: u32 = 0;
const GB_ADDR_CONFIG: u32 = 0x263e;
const BROADCAST: u32 = 0xffff_ffff;
const GET_METADATA: u32 = 2;
const GET_GEM_CREATE_INFO: u32 = 0;
const CREATE_GFX12_DCC: u64 = 1 << 16;
const UNDISCOVERED_AMBIGUOUS_MAJOR: u32 = 10;

#[derive(Clone, Copy)]
struct Field {
    shift: u32,
    mask: u64,
}

impl Field {
    const fn new(shift: u32, mask: u64) -> Field {
        Field { shift, mask }
    }

    const fn of(self, value: u64) -> u32 {
        ((value >> self.shift) & self.mask) as u32
    }
}

const fn set(shift: u32, value: u32) -> u64 {
    (value as u64) << shift
}

/// The tiling generation of an AMD GPU, by its graphics IP version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Generation {
    /// GFX6 to GFX8.
    Gfx6,
    /// GFX9.
    Gfx9,
    /// GFX10.1.
    Gfx10,
    /// GFX10.3 (RB+).
    Gfx10Rbplus,
    /// GFX11.
    Gfx11,
    /// GFX12.
    Gfx12,
}

impl Generation {
    /// The generation of graphics IP `major.minor`.
    pub fn from_ip(major: u32, minor: u32) -> Result<Generation, Unsupported> {
        match (major, minor) {
            (6..=8, _) => Ok(Self::Gfx6),
            (9, _) => Ok(Self::Gfx9),
            (10, 0..=2) => Ok(Self::Gfx10),
            (10, _) => Ok(Self::Gfx10Rbplus),
            (11, _) => Ok(Self::Gfx11),
            (12, _) => Ok(Self::Gfx12),
            _ => Err(Unsupported::Generation { major, minor }),
        }
    }

    fn tile_version(self) -> u64 {
        match self {
            Self::Gfx6 => TILE_VERSION_GFX6,
            Self::Gfx9 => TILE_VERSION_GFX9,
            Self::Gfx10 => TILE_VERSION_GFX10,
            Self::Gfx10Rbplus => TILE_VERSION_GFX10_RBPLUS,
            Self::Gfx11 => TILE_VERSION_GFX11,
            Self::Gfx12 => TILE_VERSION_GFX12,
        }
    }

    fn reads_addr_config(self) -> bool {
        matches!(
            self,
            Self::Gfx9 | Self::Gfx10 | Self::Gfx10Rbplus | Self::Gfx11
        )
    }
}

/// The pipe, packer, bank and shader engine counts in `GB_ADDR_CONFIG`, as base-2 logarithms.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AddrConfig {
    pipes: u32,
    packers: u32,
    banks: u32,
    shader_engines: u32,
}

impl AddrConfig {
    /// Decodes a `GB_ADDR_CONFIG` register value.
    #[must_use]
    pub fn from_register(value: u32) -> AddrConfig {
        let value = u64::from(value);
        AddrConfig {
            pipes: ADDR_PIPES.of(value),
            packers: ADDR_PACKERS.of(value),
            banks: ADDR_BANKS.of(value),
            shader_engines: ADDR_SHADER_ENGINES.of(value),
        }
    }
}

/// An amdgpu buffer object as the kernel describes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Buffer {
    /// The `AMDGPU_TILING_*` flags of its metadata.
    pub tiling_flags: u64,
    /// Bytes per texel of its first plane.
    pub bytes_per_pixel: u32,
    /// Whether it was created with `AMDGPU_GEM_CREATE_GFX12_DCC`.
    pub gfx12_dcc: bool,
}

/// Converts amdgpu tiling flags into modifiers for one GPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Amd {
    generation: Generation,
    addr: AddrConfig,
}

impl Amd {
    /// A converter for a GPU of `generation` with address configuration `addr`.
    #[must_use]
    pub fn new(generation: Generation, addr: AddrConfig) -> Amd {
        Amd { generation, addr }
    }

    pub(crate) fn generation(&self) -> Generation {
        self.generation
    }

    /// The modifier of `buffer`, as the kernel derives it when the buffer is scanned out.
    pub fn modifier(&self, buffer: Buffer) -> Result<u64, Unsupported> {
        match self.generation {
            Generation::Gfx6 => gfx6(buffer.tiling_flags),
            Generation::Gfx12 => Ok(gfx12(buffer)),
            _ => self.gfx9(buffer),
        }
    }

    fn gfx9(&self, buffer: Buffer) -> Result<u64, Unsupported> {
        let tiling = buffer.tiling_flags;
        let swizzle = SWIZZLE_MODE.of(tiling);
        if swizzle == 0 {
            return Ok(LINEAR);
        }
        let has_xor = swizzle >= 16;
        let block_bits = match swizzle >> 2 {
            0 => 8,
            1 | 5 => 12,
            2 | 4 | 6 => 16,
            7 => 18,
            _ => return Err(Unsupported::Swizzle(swizzle)),
        };
        let before_gfx11 = self.generation < Generation::Gfx11;
        let mut version = self.generation.tile_version();
        match swizzle & 3 {
            0 => return Err(Unsupported::Swizzle(swizzle)),
            1 if before_gfx11 && !has_xor => version = TILE_VERSION_GFX9,
            2 if before_gfx11 && !has_xor && buffer.bytes_per_pixel != DISPLAY_TEXEL_BYTES => {
                version = TILE_VERSION_GFX9;
            }
            _ => {}
        }
        if DCC_OFFSET_256B.of(tiling) != 0 {
            return Err(Unsupported::Compressed);
        }
        let mut pipe_xor = 0;
        let mut bank_xor = 0;
        let mut packers = 0;
        if has_xor {
            let room = block_bits - 8;
            let addr = self.addr;
            match version {
                TILE_VERSION_GFX11 => {
                    pipe_xor = room.min(addr.pipes);
                    packers = addr.packers;
                }
                TILE_VERSION_GFX10_RBPLUS => {
                    pipe_xor = room.min(addr.pipes);
                    packers = (room - pipe_xor).min(addr.packers);
                }
                TILE_VERSION_GFX10 => pipe_xor = room.min(addr.pipes),
                _ => {
                    pipe_xor = room.min(addr.pipes + addr.shader_engines);
                    bank_xor = (room - pipe_xor).min(addr.banks);
                }
            }
        }
        Ok(AMD
            | set(MOD_TILE, swizzle)
            | version << MOD_TILE_VERSION
            | set(MOD_PIPE_XOR_BITS, pipe_xor)
            | set(MOD_BANK_XOR_BITS, bank_xor)
            | set(MOD_PACKERS, packers))
    }
}

fn gfx6(tiling: u64) -> Result<u64, Unsupported> {
    let array_mode = ARRAY_MODE.of(tiling);
    let micro_tiled = AMD
        | TILE_VERSION_GFX6 << MOD_TILE_VERSION
        | set(MOD_TILE, array_mode)
        | set(MOD_MICROTILE, MICRO_TILE_MODE.of(tiling));
    match array_mode {
        ARRAY_LINEAR_GENERAL | ARRAY_LINEAR_ALIGNED => Ok(LINEAR),
        ARRAY_1D_TILED_THIN1 => Ok(micro_tiled),
        ARRAY_2D_TILED_THIN1 => Ok(micro_tiled
            | set(MOD_PIPE_CONFIG, PIPE_CONFIG.of(tiling))
            | set(MOD_TILE_SPLIT, TILE_SPLIT.of(tiling))
            | set(MOD_BANK_WIDTH, BANK_WIDTH.of(tiling))
            | set(MOD_BANK_HEIGHT, BANK_HEIGHT.of(tiling))
            | set(MOD_MACRO_TILE_ASPECT, MACRO_TILE_ASPECT.of(tiling))
            | set(MOD_NUM_BANKS, NUM_BANKS.of(tiling))),
        unknown => Err(Unsupported::ArrayMode(unknown)),
    }
}

fn gfx12(buffer: Buffer) -> u64 {
    let swizzle = GFX12_SWIZZLE_MODE.of(buffer.tiling_flags);
    if swizzle == 0 {
        return LINEAR;
    }
    AMD | TILE_VERSION_GFX12 << MOD_TILE_VERSION
        | set(MOD_TILE, swizzle)
        | set(MOD_DCC, u32::from(buffer.gfx12_dcc))
        | set(
            MOD_DCC_MAX_COMPRESSED_BLOCK,
            GFX12_DCC_MAX_COMPRESSED_BLOCK.of(buffer.tiling_flags),
        )
}

#[repr(C)]
struct Info {
    return_pointer: u64,
    return_size: u32,
    query: u32,
    request: [u32; 4],
}

#[repr(C)]
#[derive(Default)]
struct HwIp {
    major: u32,
    minor: u32,
    capabilities: u64,
    ib_start_alignment: u32,
    ib_size_alignment: u32,
    available_rings: u32,
    ip_discovery_version: u32,
    userq_num_slots: u32,
    pad: u32,
}

#[repr(C)]
struct Metadata {
    handle: u32,
    op: u32,
    flags: u64,
    tiling_info: u64,
    data_size_bytes: u32,
    data: [u32; 64],
}

#[repr(C)]
struct GemOp {
    handle: u32,
    op: u32,
    value: u64,
}

#[repr(C)]
#[derive(Default)]
struct CreateInfo {
    bo_size: u64,
    alignment: u64,
    domains: u64,
    domain_flags: u64,
}

const INFO: Opcode = opcode::write::<Info>(GROUP, COMMAND_BASE + 0x05);
const GEM_METADATA: Opcode = opcode::read_write::<Metadata>(GROUP, COMMAND_BASE + 0x06);
const GEM_OP: Opcode = opcode::read_write::<GemOp>(GROUP, COMMAND_BASE + 0x10);

pub(crate) fn query(device: BorrowedFd<'_>) -> Result<Amd, Error> {
    let mut ip = HwIp::default();
    info(
        device,
        INFO_HW_IP_INFO,
        [HW_IP_GFX, 0, 0, 0],
        &mut ip,
        "read the graphics IP version",
    )?;
    let generation = generation(&ip)?;
    let mut addr = 0u32;
    if generation.reads_addr_config() {
        info(
            device,
            INFO_READ_MMR_REG,
            [GB_ADDR_CONFIG, 1, BROADCAST, 0],
            &mut addr,
            "read GB_ADDR_CONFIG",
        )?;
    }
    Ok(Amd::new(generation, AddrConfig::from_register(addr)))
}

fn generation(ip: &HwIp) -> Result<Generation, Unsupported> {
    if ip.ip_discovery_version != 0 {
        return Generation::from_ip(
            (ip.ip_discovery_version >> 16) & 0xff,
            (ip.ip_discovery_version >> 8) & 0xff,
        );
    }
    if ip.major == UNDISCOVERED_AMBIGUOUS_MAJOR {
        return Err(Unsupported::Generation {
            major: ip.major,
            minor: ip.minor,
        });
    }
    Generation::from_ip(ip.major, ip.minor)
}

pub(crate) fn buffer(
    device: BorrowedFd<'_>,
    handle: &Handle<'_>,
    generation: Generation,
    bytes_per_pixel: u32,
) -> Result<Buffer, Error> {
    let gfx12_dcc = match generation {
        Generation::Gfx12 => created_flags(device, handle)? & CREATE_GFX12_DCC != 0,
        _ => false,
    };
    Ok(Buffer {
        tiling_flags: tiling_flags(device, handle)?,
        bytes_per_pixel,
        gfx12_dcc,
    })
}

fn tiling_flags(device: BorrowedFd<'_>, handle: &Handle<'_>) -> Result<u64, Error> {
    let mut metadata = Metadata {
        handle: handle.id(),
        op: GET_METADATA,
        flags: 0,
        tiling_info: 0,
        data_size_bytes: 0,
        data: [0; 64],
    };
    unsafe {
        ioctl(
            device,
            Updater::<GEM_METADATA, Metadata>::new(&mut metadata),
        )
    }
    .map_err(failed("read the buffer tiling flags"))?;
    Ok(metadata.tiling_info)
}

fn created_flags(device: BorrowedFd<'_>, handle: &Handle<'_>) -> Result<u64, Error> {
    let mut created = CreateInfo::default();
    let mut op = GemOp {
        handle: handle.id(),
        op: GET_GEM_CREATE_INFO,
        value: (&raw mut created) as u64,
    };
    unsafe { ioctl(device, Updater::<GEM_OP, GemOp>::new(&mut op)) }
        .map_err(failed("read the buffer creation flags"))?;
    Ok(created.domain_flags)
}

fn info<T>(
    device: BorrowedFd<'_>,
    query: u32,
    request: [u32; 4],
    answer: &mut T,
    action: &'static str,
) -> Result<(), Error> {
    let info = Info {
        return_pointer: (answer as *mut T) as u64,
        return_size: size_of::<T>() as u32,
        query,
        request,
    };
    unsafe { ioctl(device, Setter::<INFO, Info>::new(info)) }.map_err(failed(action))
}
