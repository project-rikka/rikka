use std::sync::atomic::{AtomicU32, Ordering};

use rikka_nt_abi::flags_of;
use rikka_vulkan::vk::{self, Format as F, ImageAspectFlags};
use smallvec::{SmallVec, smallvec};

use super::Gpu;
use crate::video;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Format {
    pub(crate) raw: F,
    pub(crate) len: u32,
    pub(crate) block: u32,
    pub(crate) layout: Layout,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Layout {
    #[default]
    Whole,
    Pairs,
    Planes,
    ThreePlanes {
        is_red_first: bool,
    },
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Plane {
    pub(crate) aspect: Option<ImageAspectFlags>,
    pub(crate) len: u32,
    pub(crate) shift: u32,
    pub(crate) row_shift: u32,
    pub(crate) after: u32,
}

const fn plain(raw: F, len: u32) -> Option<Format> {
    Some(Format {
        raw,
        len,
        block: 1,
        layout: Layout::Whole,
    })
}

const fn block(raw: F, len: u32) -> Option<Format> {
    Some(Format {
        raw,
        len,
        block: 4,
        layout: Layout::Whole,
    })
}

const fn pairs(raw: F, len: u32) -> Option<Format> {
    Some(Format {
        raw,
        len,
        block: 1,
        layout: Layout::Pairs,
    })
}

const fn planes(raw: F, len: u32) -> Option<Format> {
    Some(Format {
        raw,
        len,
        block: 1,
        layout: Layout::Planes,
    })
}

impl Format {
    pub(crate) const fn can_be_curved(number: u32) -> bool {
        matches!(number, 27 | 90 | 92)
    }

    #[allow(clippy::too_many_lines)]
    pub(crate) const fn color(number: u32) -> Option<Self> {
        match number {
            1 | 2 => plain(F::R32G32B32A32_SFLOAT, 16),
            3 => plain(F::R32G32B32A32_UINT, 16),
            4 => plain(F::R32G32B32A32_SINT, 16),
            5 | 6 => plain(F::R32G32B32_SFLOAT, 12),
            7 => plain(F::R32G32B32_UINT, 12),
            8 => plain(F::R32G32B32_SINT, 12),
            9 | 10 => plain(F::R16G16B16A16_SFLOAT, 8),
            11 => plain(F::R16G16B16A16_UNORM, 8),
            12 => plain(F::R16G16B16A16_UINT, 8),
            13 => plain(F::R16G16B16A16_SNORM, 8),
            14 => plain(F::R16G16B16A16_SINT, 8),
            15 | 16 => plain(F::R32G32_SFLOAT, 8),
            17 => plain(F::R32G32_UINT, 8),
            18 => plain(F::R32G32_SINT, 8),
            23 | 24 => plain(F::A2B10G10R10_UNORM_PACK32, 4),
            25 => plain(F::A2B10G10R10_UINT_PACK32, 4),
            26 => plain(F::B10G11R11_UFLOAT_PACK32, 4),
            27 | 28 => plain(F::R8G8B8A8_UNORM, 4),
            29 => plain(F::R8G8B8A8_SRGB, 4),
            30 => plain(F::R8G8B8A8_UINT, 4),
            31 => plain(F::R8G8B8A8_SNORM, 4),
            32 => plain(F::R8G8B8A8_SINT, 4),
            33 | 34 => plain(F::R16G16_SFLOAT, 4),
            35 => plain(F::R16G16_UNORM, 4),
            36 => plain(F::R16G16_UINT, 4),
            37 => plain(F::R16G16_SNORM, 4),
            38 => plain(F::R16G16_SINT, 4),
            39 | 41 => plain(F::R32_SFLOAT, 4),
            42 => plain(F::R32_UINT, 4),
            43 => plain(F::R32_SINT, 4),
            48 | 49 | 68 | 69 => plain(F::R8G8_UNORM, 2),
            50 => plain(F::R8G8_UINT, 2),
            51 => plain(F::R8G8_SNORM, 2),
            52 => plain(F::R8G8_SINT, 2),
            53 | 54 => plain(F::R16_SFLOAT, 2),
            56 => plain(F::R16_UNORM, 2),
            57 => plain(F::R16_UINT, 2),
            58 => plain(F::R16_SNORM, 2),
            59 => plain(F::R16_SINT, 2),
            60 | 61 => plain(F::R8_UNORM, 1),
            62 => plain(F::R8_UINT, 1),
            63 => plain(F::R8_SNORM, 1),
            64 => plain(F::R8_SINT, 1),
            65 => plain(F::A8_UNORM, 1),
            67 => plain(F::E5B9G9R9_UFLOAT_PACK32, 4),
            70 | 71 => block(F::BC1_RGBA_UNORM_BLOCK, 8),
            72 => block(F::BC1_RGBA_SRGB_BLOCK, 8),
            73 | 74 => block(F::BC2_UNORM_BLOCK, 16),
            75 => block(F::BC2_SRGB_BLOCK, 16),
            76 | 77 => block(F::BC3_UNORM_BLOCK, 16),
            78 => block(F::BC3_SRGB_BLOCK, 16),
            79 | 80 => block(F::BC4_UNORM_BLOCK, 8),
            81 => block(F::BC4_SNORM_BLOCK, 8),
            82 | 83 => block(F::BC5_UNORM_BLOCK, 16),
            84 => block(F::BC5_SNORM_BLOCK, 16),
            85 => plain(F::R5G6B5_UNORM_PACK16, 2),
            86 => plain(F::A1R5G5B5_UNORM_PACK16, 2),
            87 | 88 | 90 | 92 => plain(F::B8G8R8A8_UNORM, 4),
            91 | 93 => plain(F::B8G8R8A8_SRGB, 4),
            94 | 95 => block(F::BC6H_UFLOAT_BLOCK, 16),
            96 => block(F::BC6H_SFLOAT_BLOCK, 16),
            97 | 98 => block(F::BC7_UNORM_BLOCK, 16),
            99 => block(F::BC7_SRGB_BLOCK, 16),
            100 => plain(F::R8G8B8A8_UNORM, 4),
            101 => plain(F::A2B10G10R10_UNORM_PACK32, 4),
            102 => plain(F::R16G16B16A16_UNORM, 8),
            103 | 106 => planes(F::G8_B8R8_2PLANE_420_UNORM, 1),
            104 => planes(F::G10X6_B10X6R10X6_2PLANE_420_UNORM_3PACK16, 2),
            105 => planes(F::G16_B16R16_2PLANE_420_UNORM, 2),
            107 => pairs(F::R8G8B8A8_UNORM, 4),
            108 | 109 => pairs(F::R16G16B16A16_UNORM, 8),
            115 => plain(F::A4R4G4B4_UNORM_PACK16, 2),
            _ => None,
        }
    }

    pub(crate) const fn depth(number: u32) -> Option<Self> {
        match number {
            19..=22 => plain(F::D32_SFLOAT_S8_UINT, 8),
            39..=41 => plain(F::D32_SFLOAT, 4),
            44..=47 => plain(F::D24_UNORM_S8_UINT, 4),
            53 | 55 | 56 => plain(F::D16_UNORM, 2),
            _ => None,
        }
    }

    pub(crate) fn is_real_for_24_bits(&self) -> bool {
        self.raw == F::D32_SFLOAT_S8_UINT && self.len == 4
    }

    pub(crate) const fn depth_len(number: u32) -> u32 {
        match number {
            55 | 56 | 53 => 2,
            60..=62 | 22 | 47 => 1,
            _ => 4,
        }
    }

    pub(crate) const fn is_depth_only(number: u32) -> bool {
        matches!(number, 19..=22 | 40 | 44..=47 | 55)
    }

    pub(crate) const fn is_part_of_depth(number: u32) -> bool {
        matches!(number, 21 | 22 | 46 | 47)
    }

    pub(crate) const fn has_alpha(number: u32) -> bool {
        !matches!(number, 88 | 92 | 93)
    }

    pub(crate) fn components(number: u32) -> vk::ComponentMapping {
        use vk::ComponentSwizzle as S;
        match number {
            22 | 47 => vk::ComponentMapping {
                r: S::ZERO,
                g: S::R,
                b: S::ZERO,
                a: S::ONE,
            },
            _ if !Self::has_alpha(number) => vk::ComponentMapping {
                a: S::ONE,
                ..vk::ComponentMapping::default()
            },
            _ => vk::ComponentMapping::default(),
        }
    }

    pub(crate) const fn aspect_of_view(number: u32) -> ImageAspectFlags {
        match number {
            22 | 47 => ImageAspectFlags::STENCIL,
            _ => ImageAspectFlags::DEPTH,
        }
    }

    pub(crate) fn aspects(&self) -> ImageAspectFlags {
        match self.raw {
            F::D32_SFLOAT | F::D16_UNORM => ImageAspectFlags::DEPTH,
            F::D32_SFLOAT_S8_UINT | F::D24_UNORM_S8_UINT => {
                ImageAspectFlags::DEPTH | ImageAspectFlags::STENCIL
            }
            _ => ImageAspectFlags::COLOR,
        }
    }

    pub(crate) const fn rows(&self, width: u32, height: u32) -> (u32, u32) {
        let below = match self.layout {
            Layout::Planes | Layout::ThreePlanes { .. } => height.div_ceil(2),
            Layout::Whole | Layout::Pairs => 0,
        };
        (
            width.div_ceil(self.block) * self.len,
            height.div_ceil(self.block) + below,
        )
    }

    pub(crate) fn planes(&self) -> SmallVec<[Plane; 2]> {
        let plane = |aspect, len, shift| Plane {
            aspect,
            len,
            shift,
            row_shift: 0,
            after: 0,
        };
        match self.layout {
            Layout::Whole | Layout::Pairs => smallvec![plane(None, self.len, 0)],
            Layout::Planes => smallvec![
                plane(Some(ImageAspectFlags::PLANE_0), self.len, 0),
                plane(Some(ImageAspectFlags::PLANE_1), self.len * 2, 1),
            ],
            Layout::ThreePlanes { is_red_first } => {
                let mut colors = [ImageAspectFlags::PLANE_1, ImageAspectFlags::PLANE_2];
                if is_red_first {
                    colors.reverse();
                }
                let color = |after: u32| Plane {
                    row_shift: 1,
                    after,
                    ..plane(Some(colors[after as usize]), self.len, 1)
                };
                smallvec![
                    plane(Some(ImageAspectFlags::PLANE_0), self.len, 0),
                    color(0),
                    color(1),
                ]
            }
        }
    }

    pub(crate) fn plane_seen(&self, view: Self) -> Plane {
        let planes = self.planes();
        let seen = planes.iter().find(|plane| plane.len == view.len);
        *seen.unwrap_or(&planes[0])
    }

    pub(crate) const fn stored_width(&self, width: u32) -> u32 {
        match self.layout {
            Layout::Pairs => width.div_ceil(2),
            Layout::Whole | Layout::Planes | Layout::ThreePlanes { .. } => width,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Numbers {
    Real,
    Signed,
    Unsigned,
}

impl Numbers {
    pub(crate) fn of(format: vk::Format) -> Self {
        use vk::Format as F;
        match format {
            F::R32G32B32A32_UINT
            | F::R16G16B16A16_UINT
            | F::R32G32_UINT
            | F::A2B10G10R10_UINT_PACK32
            | F::R8G8B8A8_UINT
            | F::R16G16_UINT
            | F::R32_UINT
            | F::R8G8_UINT
            | F::R16_UINT
            | F::R8_UINT => Self::Unsigned,
            F::R32G32B32A32_SINT
            | F::R16G16B16A16_SINT
            | F::R32G32_SINT
            | F::R8G8B8A8_SINT
            | F::R16G16_SINT
            | F::R32_SINT
            | F::R8G8_SINT
            | F::R16_SINT
            | F::R8_SINT => Self::Signed,
            _ => Self::Real,
        }
    }

    pub(crate) fn clear_color(self, color: [f32; 4]) -> vk::ClearColorValue {
        match self {
            Self::Real => vk::ClearColorValue { float32: color },
            Self::Signed => vk::ClearColorValue {
                int32: color.map(|part| part as i32),
            },
            Self::Unsigned => vk::ClearColorValue {
                uint32: color.map(|part| part as u32),
            },
        }
    }
}

impl Gpu {
    pub(crate) fn fit(&self, format: Format) -> Format {
        if format.raw == vk::Format::D24_UNORM_S8_UINT && !self.has_24_bit_depth() {
            Format {
                raw: vk::Format::D32_SFLOAT_S8_UINT,
                ..format
            }
        } else {
            format
        }
    }

    pub(crate) fn depth_format(&self, number: u32) -> Option<Format> {
        Format::depth(number).map(|format| self.fit(format))
    }

    fn reads_without_format(&self, format: Format) -> bool {
        if self.features.shader_storage_image_read_without_format == vk::FALSE {
            return false;
        }
        let mut known = vk::FormatProperties3::default();
        let mut properties = vk::FormatProperties2::default().push_next(&mut known);
        unsafe {
            self.instance.get_physical_device_format_properties2(
                self.physical,
                format.raw,
                &mut properties,
            );
        }
        known
            .optimal_tiling_features
            .contains(vk::FormatFeatureFlags2::STORAGE_READ_WITHOUT_FORMAT)
    }

    pub(crate) fn format_support(&self, number: u32) -> u32 {
        const FORMATS: usize = 256;
        const UNKNOWN: u32 = 0;
        static KNOWN: [AtomicU32; FORMATS] = [const { AtomicU32::new(UNKNOWN) }; FORMATS];
        let Some(known) = KNOWN.get(number as usize) else {
            return self.find_format_support(number);
        };
        match known.load(Ordering::Relaxed) {
            UNKNOWN => {
                let support = self.find_format_support(number);
                known.store(support, Ordering::Relaxed);
                support
            }
            support => support,
        }
    }

    fn find_format_support(&self, number: u32) -> u32 {
        const SAMPLES: u32 = 0x1;
        const RENDERS: u32 = 0x2;
        const BLENDS: u32 = 0x4;
        const RENDERS_SAMPLES: u32 = 0x8;
        const LOADS_SAMPLES: u32 = 0x10;
        const HOLDS_VERTICES: u32 = 0x100;
        const IS_WRITABLE: u32 = 0x200;
        const IS_IN_BUFFERS: u32 = 0x400;
        const HAS_LOGIC: u32 = 0x2000;
        const HAS_TILES: u32 = 0x1_0000;
        const IS_READ_WHEN_WRITABLE: u32 = 0x2_0000;
        const GATHERS: u32 = 0x4000;
        const NOTHING: u32 = 0x8000_0000;
        const RENDERS_ALL: u32 = RENDERS | RENDERS_SAMPLES | LOADS_SAMPLES;
        const ONLY_SEEN: u32 = SAMPLES | LOADS_SAMPLES | GATHERS;
        if let Some(support) = video::format_support(number) {
            return support;
        }
        use vk::FormatFeatureFlags2 as F;
        let depth = self
            .depth_format(number)
            .filter(|_| Format::is_depth_only(number));
        let known = depth.or_else(|| Format::color(number));
        let sparse = &self.properties.sparse_properties;
        let has_tiles = self.features.sparse_residency_image_2d == vk::TRUE
            && sparse.residency_standard_2d_block_shape == vk::TRUE;
        let has_logic = self.features.logic_op == vk::TRUE;
        let support = known.map_or(0, |known| {
            let features = self.features_of(known);
            let images = features.optimal_tiling_features;
            let buffers = features.buffer_features;
            flags_of([
                (images.contains(F::SAMPLED_IMAGE), SAMPLES | GATHERS),
                (has_tiles && images.contains(F::SAMPLED_IMAGE), HAS_TILES),
                (images.contains(F::COLOR_ATTACHMENT), RENDERS_ALL),
                (has_logic && images.contains(F::COLOR_ATTACHMENT), HAS_LOGIC),
                (images.contains(F::COLOR_ATTACHMENT_BLEND), BLENDS),
                (images.contains(F::DEPTH_STENCIL_ATTACHMENT), RENDERS_ALL),
                (images.contains(F::STORAGE_IMAGE), IS_WRITABLE),
                (
                    images.contains(F::STORAGE_IMAGE) && self.reads_without_format(known),
                    IS_READ_WHEN_WRITABLE,
                ),
                (buffers.contains(F::VERTEX_BUFFER), HOLDS_VERTICES),
                (buffers.contains(F::UNIFORM_TEXEL_BUFFER), IS_IN_BUFFERS),
            ])
        });
        let support = if Format::is_part_of_depth(number) {
            support & ONLY_SEEN
        } else {
            support
        };
        if support == 0 {
            NOTHING
        } else {
            support | video::processed(number)
        }
    }

    pub(crate) fn features_of(&self, format: Format) -> vk::FormatProperties3<'static> {
        unsafe { self.instance.device_format(self.physical, format.raw) }
    }

    pub(crate) fn takes_samples(&self, number: u32, samples: u32) -> bool {
        let limits = self.properties.limits;
        let depth = self
            .depth_format(number)
            .filter(|_| Format::is_depth_only(number));
        let (counts, needed) = if depth.is_some() {
            (
                limits.framebuffer_depth_sample_counts,
                vk::FormatFeatureFlags2::DEPTH_STENCIL_ATTACHMENT,
            )
        } else {
            (
                limits.framebuffer_color_sample_counts,
                vk::FormatFeatureFlags2::COLOR_ATTACHMENT,
            )
        };
        let is_known = depth
            .or_else(|| Format::color(number))
            .is_some_and(|known| {
                let features = self.features_of(known);
                features.optimal_tiling_features.contains(needed)
            });
        is_known
            && !Format::is_part_of_depth(number)
            && samples.is_power_of_two()
            && counts.contains(vk::SampleCountFlags::from_raw(samples))
    }
}
