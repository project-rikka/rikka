use crate::bytes::{Reader, Writer};
use crate::error::DecodeError;

macro_rules! wire_enum {
    ($(#[$meta:meta])* $name:ident as $field:literal { $($variant:ident = $value:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name {
            $($variant),+
        }

        impl $name {
            pub const ALL: &[$name] = &[$($name::$variant),+];

            #[must_use]
            pub const fn to_wire(self) -> u8 {
                match self {
                    $($name::$variant => $value),+
                }
            }

            pub fn from_wire(value: u8) -> Result<$name, DecodeError> {
                match value {
                    $($value => Ok($name::$variant),)+
                    other => Err(DecodeError::InvalidValue { field: $field, value: u64::from(other) }),
                }
            }
        }
    };
}

wire_enum!(Codec as "codec" { H264 = 1, H265 = 2, Av1 = 3 });
wire_enum!(Chroma as "chroma" { Yuv420 = 1, Yuv444 = 2 });
wire_enum!(Depth as "depth" { Eight = 8, Ten = 10 });
wire_enum!(Refusal as "refusal" { WrongPassword = 1, UnknownToken = 2, Throttled = 3, Unavailable = 4 });
wire_enum!(EndReason as "end reason" {
    Replaced = 1,
    Stopped = 2,
    SignedOut = 3,
    Disconnected = 4,
    Unsupported = 5,
});
wire_enum!(StreamKind as "stream kind" { File = 1, Clipboard = 2 });
wire_enum!(Button as "button" { Primary = 0, Middle = 1, Secondary = 2, Back = 3, Forward = 4 });
wire_enum!(PointerMode as "pointer mode" { Absolute = 0, Relative = 1 });

/// How a stream stores its samples.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PictureFormat {
    pub chroma: Chroma,
    pub depth: Depth,
}

impl PictureFormat {
    /// Every format, in the order of the bits of [`PictureFormats`].
    pub const ALL: &[PictureFormat] = &[
        PictureFormat::new(Chroma::Yuv420, Depth::Eight),
        PictureFormat::new(Chroma::Yuv420, Depth::Ten),
        PictureFormat::new(Chroma::Yuv444, Depth::Eight),
        PictureFormat::new(Chroma::Yuv444, Depth::Ten),
    ];

    #[must_use]
    pub const fn new(chroma: Chroma, depth: Depth) -> PictureFormat {
        PictureFormat { chroma, depth }
    }

    const fn bit(self) -> u8 {
        let chroma = match self.chroma {
            Chroma::Yuv420 => 0,
            Chroma::Yuv444 => 2,
        };
        let depth = match self.depth {
            Depth::Eight => 0,
            Depth::Ten => 1,
        };
        1 << (chroma + depth)
    }

    pub(crate) fn write(self, writer: &mut Writer<'_>) {
        writer.u8(self.chroma.to_wire()).u8(self.depth.to_wire());
    }

    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<PictureFormat, DecodeError> {
        Ok(PictureFormat {
            chroma: Chroma::from_wire(reader.u8()?)?,
            depth: Depth::from_wire(reader.u8()?)?,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PictureFormats(u8);

impl PictureFormats {
    #[must_use]
    pub const fn with(self, format: PictureFormat) -> PictureFormats {
        PictureFormats(self.0 | format.bit())
    }

    #[must_use]
    pub const fn contains(self, format: PictureFormat) -> bool {
        self.0 & format.bit() != 0
    }

    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }

    #[must_use]
    pub const fn from_bits(bits: u8) -> PictureFormats {
        PictureFormats(bits)
    }
}

impl FromIterator<PictureFormat> for PictureFormats {
    fn from_iter<I: IntoIterator<Item = PictureFormat>>(formats: I) -> PictureFormats {
        formats
            .into_iter()
            .fold(PictureFormats::default(), PictureFormats::with)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Viewport {
    pub width: u32,
    pub height: u32,
    pub refresh_mhz: u32,
}

impl Viewport {
    pub(crate) fn write(&self, writer: &mut Writer<'_>) {
        writer
            .u32(self.width)
            .u32(self.height)
            .u32(self.refresh_mhz);
    }

    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Viewport, DecodeError> {
        Ok(Viewport {
            width: reader.u32()?,
            height: reader.u32()?,
            refresh_mhz: reader.u32()?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Decoder {
    pub codec: Codec,
    pub formats: PictureFormats,
    pub max_width: u16,
    pub max_height: u16,
}

impl Decoder {
    pub(crate) fn write(&self, writer: &mut Writer<'_>) {
        writer
            .u8(self.codec.to_wire())
            .u8(self.formats.bits())
            .u16(self.max_width)
            .u16(self.max_height);
    }

    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Decoder, DecodeError> {
        Ok(Decoder {
            codec: Codec::from_wire(reader.u8()?)?,
            formats: PictureFormats::from_bits(reader.u8()?),
            max_width: reader.u16()?,
            max_height: reader.u16()?,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Display {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub refresh_mhz: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stream {
    pub stream: u16,
    pub codec: Codec,
    pub format: PictureFormat,
    pub width: u32,
    pub height: u32,
    pub frame_rate_mhz: u32,
    pub encoder: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CursorShape {
    pub serial: u32,
    pub width: u16,
    pub height: u16,
    pub hotspot_x: i16,
    pub hotspot_y: i16,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub target_bps: u64,
    pub estimate_bps: u64,
    pub frame_rate_mhz: u32,
    pub encode_us: u32,
    pub protection_permille: u16,
    pub loss_permille: u16,
    pub rtt_us: u32,
}
