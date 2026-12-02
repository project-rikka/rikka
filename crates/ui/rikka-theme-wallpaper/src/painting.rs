use bytemuck::{Pod, Zeroable};
use rikka_gpu::{
    Compute, ComputeImage, ComputedCopy, ComputedFrame, Dispatch, ImageFormat, Ticket,
};
use rikka_material_color::Rgb;

use crate::scheme::Scheme;

const WORKGROUP: u32 = 16;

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

pub(crate) fn paint(
    compute: &Compute,
    scheme: &Scheme,
    extent: [u32; 2],
) -> rikka_gpu::Result<ComputedFrame> {
    let (image, ticket) = record(compute, scheme, extent)?;
    ComputedFrame::new(
        extent[0],
        extent[1],
        vec![([0, 0], ComputedCopy::whole(&image, &ticket)?)],
    )
}

fn record(
    compute: &Compute,
    scheme: &Scheme,
    extent: [u32; 2],
) -> rikka_gpu::Result<(ComputeImage, Ticket)> {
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
    let ticket = batch.submit()?;
    Ok((image, ticket))
}

fn with(color: Rgb, amount: f32) -> [f32; 4] {
    let [red, green, blue] = [color.red, color.green, color.blue].map(linear);
    [red, green, blue, amount]
}

fn linear(encoded: u8) -> f32 {
    let value = f32::from(encoded) / 255.0;
    match value <= 0.040_45 {
        true => value / 12.92,
        false => ((value + 0.055) / 1.055).powf(2.4),
    }
}
