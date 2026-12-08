use std::time::Duration;

use bytemuck::{Pod, Zeroable};
use rikka_gpu::{
    Batch, Capability, Compute, ComputeImage, ComputedCopy, ComputedFrame, Dispatch, ImageFormat,
};
use rikka_material_color::Rgb;
use rikka_picture::SharedGpu;

use crate::scheme::Scheme;

const WORKGROUP: u32 = 16;
const COMPUTE_PUBLISHED_WITHIN: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Painting {
    pub(crate) scheme: Scheme,
    pub(crate) extent: [u32; 2],
}

impl Painting {
    pub fn read_rgba8(self) -> rikka_gpu::Result<Vec<u8>> {
        let compute = SharedGpu::compute(COMPUTE_PUBLISHED_WITHIN)
            .ok_or(rikka_gpu::Error::NotEnabled(Capability::Compute))?;
        let (image, mut batch) = self.record(&compute)?;
        let pixels = batch.download(&image, [0, 0], self.extent);
        batch.submit()?;
        pixels.wait()
    }

    pub(crate) fn paint(self, compute: &Compute) -> rikka_gpu::Result<ComputedFrame> {
        let (image, batch) = self.record(compute)?;
        let ticket = batch.submit()?;
        ComputedFrame::new(
            self.extent[0],
            self.extent[1],
            vec![([0, 0], ComputedCopy::whole(&image, &ticket)?)],
        )
    }

    fn record(self, compute: &Compute) -> rikka_gpu::Result<(ComputeImage, Batch)> {
        let (scheme, extent) = (self.scheme, self.extent);
        let recipe = scheme.variant.recipe();
        let kernel = compute.kernel(shaders_theme_wallpaper::WALLPAPER_COMP)?;
        let image = compute.image(extent[0], extent[1], ImageFormat::Rgba8)?;
        let push = Push {
            extent,
            target: image.slot(),
            grain: recipe.grain,
            ground: with(scheme.ground, recipe.vignette),
            glows: [0, 1, 2].map(|index| with(scheme.glows[index], recipe.glow_strengths[index])),
            cloth: with(scheme.cloth, recipe.fold_depth),
            sheen: with(scheme.sheen, recipe.sheen_intensity),
            shade: with(scheme.shade, recipe.valley_depth),
        };
        let groups = [
            extent[0].div_ceil(WORKGROUP),
            extent[1].div_ceil(WORKGROUP),
            1,
        ];
        let mut batch = compute.batch();
        batch.dispatch(
            &kernel,
            Dispatch::new(groups)
                .writes(&image)
                .push(bytemuck::bytes_of(&push)),
        );
        Ok((image, batch))
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Push {
    extent: [u32; 2],
    target: u32,
    grain: f32,
    ground: [f32; 4],
    glows: [[f32; 4]; 3],
    cloth: [f32; 4],
    sheen: [f32; 4],
    shade: [f32; 4],
}

const _: () = assert!(size_of::<Push>() == 128);

fn with(color: Rgb, amount: f32) -> [f32; 4] {
    let [red, green, blue] = [color.red, color.green, color.blue]
        .map(|encoded| rikka_types::srgb::to_linear(f32::from(encoded) / 255.0));
    [red, green, blue, amount]
}
