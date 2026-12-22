use std::fmt;

use ash::vk;
use ash::vk::native;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum VideoChroma {
    #[default]
    Yuv420,
    Yuv444,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum VideoDepth {
    #[default]
    Eight,
    Ten,
}

/// How coded video stores its samples; always one luma and one interleaved chroma plane.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct VideoFormat {
    pub chroma: VideoChroma,
    pub depth: VideoDepth,
}

impl VideoFormat {
    /// The format whose image Vulkan Video codes from and into.
    #[must_use]
    pub fn image(self) -> vk::Format {
        match (self.chroma, self.depth) {
            (VideoChroma::Yuv420, VideoDepth::Eight) => vk::Format::G8_B8R8_2PLANE_420_UNORM,
            (VideoChroma::Yuv420, VideoDepth::Ten) => {
                vk::Format::G10X6_B10X6R10X6_2PLANE_420_UNORM_3PACK16
            }
            (VideoChroma::Yuv444, VideoDepth::Eight) => vk::Format::G8_B8R8_2PLANE_444_UNORM,
            (VideoChroma::Yuv444, VideoDepth::Ten) => {
                vk::Format::G10X6_B10X6R10X6_2PLANE_444_UNORM_3PACK16
            }
        }
    }

    /// The formats that view the luma and the chroma plane of [`VideoFormat::image`].
    #[must_use]
    pub fn planes(self) -> [vk::Format; 2] {
        match self.depth {
            VideoDepth::Eight => [vk::Format::R8_UNORM, vk::Format::R8G8_UNORM],
            VideoDepth::Ten => [vk::Format::R16_UNORM, vk::Format::R16G16_UNORM],
        }
    }

    #[must_use]
    pub fn subsampling(self) -> vk::VideoChromaSubsamplingFlagsKHR {
        match self.chroma {
            VideoChroma::Yuv420 => vk::VideoChromaSubsamplingFlagsKHR::TYPE_420,
            VideoChroma::Yuv444 => vk::VideoChromaSubsamplingFlagsKHR::TYPE_444,
        }
    }

    #[must_use]
    pub fn component_depth(self) -> vk::VideoComponentBitDepthFlagsKHR {
        match self.depth {
            VideoDepth::Eight => vk::VideoComponentBitDepthFlagsKHR::TYPE_8,
            VideoDepth::Ten => vk::VideoComponentBitDepthFlagsKHR::TYPE_10,
        }
    }

    /// The H.265 profile that codes this format.
    #[must_use]
    pub fn h265_profile(self) -> native::StdVideoH265ProfileIdc {
        match (self.chroma, self.depth) {
            (VideoChroma::Yuv420, VideoDepth::Eight) => {
                native::StdVideoH265ProfileIdc_STD_VIDEO_H265_PROFILE_IDC_MAIN
            }
            (VideoChroma::Yuv420, VideoDepth::Ten) => {
                native::StdVideoH265ProfileIdc_STD_VIDEO_H265_PROFILE_IDC_MAIN_10
            }
            (VideoChroma::Yuv444, _) => {
                native::StdVideoH265ProfileIdc_STD_VIDEO_H265_PROFILE_IDC_FORMAT_RANGE_EXTENSIONS
            }
        }
    }

    /// How many samples all planes of a picture hold.
    #[must_use]
    pub fn samples(self, width: u32, height: u32) -> u64 {
        let pixels = u64::from(width) * u64::from(height);
        match self.chroma {
            VideoChroma::Yuv420 => pixels * 3 / 2,
            VideoChroma::Yuv444 => pixels * 3,
        }
    }
}

impl fmt::Display for VideoFormat {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let chroma = match self.chroma {
            VideoChroma::Yuv420 => "4:2:0",
            VideoChroma::Yuv444 => "4:4:4",
        };
        let depth = match self.depth {
            VideoDepth::Eight => 8,
            VideoDepth::Ten => 10,
        };
        write!(formatter, "{chroma} {depth}-bit")
    }
}
