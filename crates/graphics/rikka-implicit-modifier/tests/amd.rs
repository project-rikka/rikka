use rikka_implicit_modifier::{AddrConfig, Amd, Buffer, Generation, LINEAR, Unsupported};

const VEGA10_ADDR: u32 = 0x0810_4002;
const NAVI21_ADDR: u32 = 0x0000_0404;
const NAVI31_ADDR: u32 = 0x0000_0505;

type Case = (
    &'static str,
    (u32, u32),
    u32,
    Buffer,
    Result<u64, Unsupported>,
);

fn buffer(tiling_flags: u64, bytes_per_pixel: u32) -> Buffer {
    Buffer {
        tiling_flags,
        bytes_per_pixel,
        gfx12_dcc: false,
    }
}

fn resolved(ip: (u32, u32), addr: u32, buffer: Buffer) -> Result<u64, Unsupported> {
    let generation = Generation::from_ip(ip.0, ip.1)?;
    Amd::new(generation, AddrConfig::from_register(addr)).modifier(buffer)
}

#[test]
fn tiling_flags_convert_like_the_kernel() {
    let cases: [Case; 16] = [
        (
            "unset flags",
            (10, 3),
            NAVI21_ADDR,
            buffer(0, 4),
            Ok(LINEAR),
        ),
        (
            "linear swizzle",
            (11, 0),
            NAVI31_ADDR,
            buffer(0x7 << 29, 4),
            Ok(LINEAR),
        ),
        (
            "gfx9 64K_S_X",
            (9, 0),
            VEGA10_ADDR,
            buffer(25, 4),
            Ok(0x0200_0000_0480_1901),
        ),
        (
            "gfx10.1 64K_S",
            (10, 1),
            NAVI21_ADDR,
            buffer(9, 4),
            Ok(0x0200_0000_0000_0901),
        ),
        (
            "gfx10.3 64K_R_X",
            (10, 3),
            NAVI21_ADDR,
            buffer(27, 4),
            Ok(0x0200_0000_2080_1B03),
        ),
        (
            "gfx10.3 64K_D 32bpp",
            (10, 3),
            NAVI21_ADDR,
            buffer(10, 4),
            Ok(0x0200_0000_0000_0A03),
        ),
        (
            "gfx10.3 64K_D 64bpp",
            (10, 3),
            NAVI21_ADDR,
            buffer(10, 8),
            Ok(0x0200_0000_0000_0A01),
        ),
        (
            "gfx11 256K_R_X",
            (11, 0),
            NAVI31_ADDR,
            buffer(31, 4),
            Ok(0x0200_0000_28A0_1F04),
        ),
        (
            "Z microtiling",
            (10, 3),
            NAVI21_ADDR,
            buffer(24, 4),
            Err(Unsupported::Swizzle(24)),
        ),
        (
            "DCC",
            (10, 3),
            NAVI21_ADDR,
            buffer(27 | 0x40 << 5, 4),
            Err(Unsupported::Compressed),
        ),
        (
            "gfx12 64K_2D",
            (12, 0),
            0,
            Buffer {
                tiling_flags: 3 | 2 << 3,
                bytes_per_pixel: 4,
                gfx12_dcc: true,
            },
            Ok(0x0200_0000_0008_2305),
        ),
        ("gfx12 linear", (12, 0), 0, buffer(2 << 3, 4), Ok(LINEAR)),
        (
            "gfx6 2D thin",
            (8, 0),
            0,
            buffer(
                4 | 0xc << 4 | 2 << 9 | 1 << 15 | 2 << 17 | 1 << 19 | 3 << 21,
                4,
            ),
            Ok(0x0200_0001_B298_0400),
        ),
        (
            "gfx6 1D thin",
            (7, 0),
            0,
            buffer(2 | 1 << 12, 4),
            Ok(0x0200_0000_0000_4200),
        ),
        ("gfx6 linear aligned", (6, 0), 0, buffer(1, 4), Ok(LINEAR)),
        (
            "gfx6 1D thick",
            (8, 0),
            0,
            buffer(3, 4),
            Err(Unsupported::ArrayMode(3)),
        ),
    ];
    for (name, ip, addr, buffer, expected) in cases {
        assert_eq!(resolved(ip, addr, buffer), expected, "{name}");
    }
}

#[test]
fn unknown_graphics_ip_is_refused() {
    assert_eq!(
        Generation::from_ip(13, 0),
        Err(Unsupported::Generation {
            major: 13,
            minor: 0
        })
    );
}
