use std::hash::Hasher;

use ash::vk;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec2};
use rustc_hash::{FxHashMap, FxHasher};

use crate::error::{Error, Result};
use crate::gpu::NONE_INDEX;
use rikka_gpu::Filtering;
use rikka_gpu::core::image::GpuImage;
use rikka_gpu::texture::{TextureId, TexturePool};

pub const MAX_SCREENS: u32 = 64;

const MAPPING_UV: u32 = 0;
const MAPPING_PROJECTED: u32 = 1;
const MAPPING_FRAMED: u32 = 2;

const UNFRAMED: [f32; 4] = [1.0, 1.0, 0.0, 0.0];

const ENCODING_LINEAR: u32 = 0;
const ENCODING_DISPLAY: u32 = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum ScreenMapping {
    #[default]
    Uv,
    Framed(UvFrame),
    Projected(Mat4),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UvFrame {
    pub scale: Vec2,
    pub offset: Vec2,
}

impl UvFrame {
    pub const WHOLE: Self = Self {
        scale: Vec2::ONE,
        offset: Vec2::ZERO,
    };
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Screen {
    pub texture: Option<TextureId>,
    pub mapping: ScreenMapping,
}

impl Screen {
    pub const BLANK: Self = Self {
        texture: None,
        mapping: ScreenMapping::Uv,
    };

    pub fn uv(texture: TextureId) -> Self {
        Self {
            texture: Some(texture),
            mapping: ScreenMapping::Uv,
        }
    }

    pub fn framed(texture: TextureId, frame: UvFrame) -> Self {
        Self {
            texture: Some(texture),
            mapping: ScreenMapping::Framed(frame),
        }
    }

    pub fn projected(texture: TextureId, view_projection: Mat4) -> Self {
        Self {
            texture: Some(texture),
            mapping: ScreenMapping::Projected(view_projection),
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct GpuScreen {
    pub view_projection: [f32; 16],
    pub image: u32,
    pub sampler: u32,
    pub mapping: u32,
    pub encoding: u32,
    pub frame: [f32; 4],
}

const BLANK: GpuScreen = GpuScreen {
    view_projection: [0.0; 16],
    image: NONE_INDEX,
    sampler: 0,
    mapping: MAPPING_UV,
    encoding: ENCODING_LINEAR,
    frame: UNFRAMED,
};

#[derive(Default)]
pub(crate) struct ScreenTable {
    entries: Vec<GpuScreen>,
    sources: Vec<Option<TextureId>>,
}

impl ScreenTable {
    pub(crate) fn resolve(
        &mut self,
        screens: &[(u32, Screen)],
        own_output: TextureId,
        textures: &TexturePool,
    ) -> Result<()> {
        self.entries.clear();
        self.sources.clear();
        let Some(highest) = screens.iter().map(|&(slot, _)| slot).max() else {
            return Ok(());
        };
        if highest >= MAX_SCREENS {
            return Err(Error::Invalid(format!(
                "screen slot {highest} is outside the {MAX_SCREENS} screen slots"
            )));
        }
        let count = highest as usize + 1;
        self.entries.resize(count, BLANK);
        self.sources.resize(count, None);
        for &(slot, screen) in screens {
            let slot = slot as usize;
            let shown = screen
                .texture
                .filter(|&texture| texture != own_output)
                .and_then(|texture| {
                    let image = textures
                        .image(texture)
                        .filter(|image| is_sampleable(image))?;
                    Some((texture, textures.slot(texture)?, image))
                });
            let Some((texture, image_slot, image)) = shown else {
                self.entries[slot] = BLANK;
                self.sources[slot] = None;
                continue;
            };
            let (mapping, view_projection, frame) = match screen.mapping {
                ScreenMapping::Uv => (MAPPING_UV, [0.0; 16], UNFRAMED),
                ScreenMapping::Framed(UvFrame { scale, offset }) => (
                    MAPPING_FRAMED,
                    [0.0; 16],
                    [scale.x, scale.y, offset.x, offset.y],
                ),
                ScreenMapping::Projected(matrix) => {
                    (MAPPING_PROJECTED, matrix.to_cols_array(), UNFRAMED)
                }
            };
            self.entries[slot] = GpuScreen {
                view_projection,
                image: image_slot,
                sampler: Filtering::LinearClamp.slot(),
                mapping,
                encoding: encoding_of(image.format()),
                frame,
            };
            self.sources[slot] = Some(texture);
        }
        Ok(())
    }

    pub(crate) fn sources(&self) -> impl Iterator<Item = TextureId> + '_ {
        self.sources.iter().flatten().copied()
    }

    pub(crate) fn entries(&self) -> &[GpuScreen] {
        &self.entries
    }

    pub(crate) fn signature(&self, revisions: &OutputRevisions) -> u64 {
        let mut hasher = FxHasher::default();
        hasher.write(bytemuck::cast_slice(&self.entries));
        for source in self.sources.iter().flatten() {
            hasher.write_u64(revisions.of(*source));
        }
        hasher.finish()
    }
}

#[derive(Default)]
pub(crate) struct OutputRevisions {
    revisions: FxHashMap<TextureId, u64>,
}

impl OutputRevisions {
    pub(crate) fn record(&mut self, output: TextureId, content: u64, still: bool, frame: u64) {
        let mut hasher = FxHasher::default();
        hasher.write_u64(content);
        if !still {
            hasher.write_u64(frame);
        }
        self.revisions.insert(output, hasher.finish());
    }

    pub(crate) fn forget(&mut self, output: TextureId) {
        self.revisions.remove(&output);
    }

    fn of(&self, texture: TextureId) -> u64 {
        self.revisions.get(&texture).copied().unwrap_or(0)
    }
}

pub(crate) fn is_sampleable(image: &GpuImage) -> bool {
    image.holds_content() && image.access().layout == vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL
}

pub(crate) fn encoding_of(format: vk::Format) -> u32 {
    match format {
        vk::Format::R8G8B8A8_UNORM
        | vk::Format::B8G8R8A8_UNORM
        | vk::Format::A2R10G10B10_UNORM_PACK32
        | vk::Format::A2B10G10R10_UNORM_PACK32 => ENCODING_DISPLAY,
        _ => ENCODING_LINEAR,
    }
}
