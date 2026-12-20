mod adjusted;
mod separable;

use rikka_psd::BlendMode;
use rikka_vector::{BlendMode as Mixing, luminosity, set_luminosity};

pub(crate) use crate::blend::adjusted::blend_adjusted;
pub(crate) use crate::blend::separable::Blend;
use crate::blend::separable::{
    ColorBurn, ColorDodge, Darken, Difference, Divide, Exclusion, HardLight, HardMix, Lighten,
    LinearBurn, LinearDodge, LinearLight, Multiply, Normal, Overlay, PinLight, Screen, SoftLight,
    Subtract, VividLight,
};
use crate::space::{Space, SpaceKind};

pub(crate) trait Blending {
    type Output;

    fn separable<B: Blend>(self) -> Self::Output;

    fn per_pixel(self) -> Self::Output;
}

pub(crate) fn blending<W: Blending>(mode: BlendMode, work: W) -> W::Output {
    match mode {
        BlendMode::Normal | BlendMode::PassThrough | BlendMode::Unknown(_) => {
            work.separable::<Normal>()
        }
        BlendMode::Multiply => work.separable::<Multiply>(),
        BlendMode::Screen => work.separable::<Screen>(),
        BlendMode::Overlay => work.separable::<Overlay>(),
        BlendMode::Darken => work.separable::<Darken>(),
        BlendMode::Lighten => work.separable::<Lighten>(),
        BlendMode::ColorDodge => work.separable::<ColorDodge>(),
        BlendMode::ColorBurn => work.separable::<ColorBurn>(),
        BlendMode::LinearDodge => work.separable::<LinearDodge>(),
        BlendMode::LinearBurn => work.separable::<LinearBurn>(),
        BlendMode::HardLight => work.separable::<HardLight>(),
        BlendMode::SoftLight => work.separable::<SoftLight>(),
        BlendMode::VividLight => work.separable::<VividLight>(),
        BlendMode::LinearLight => work.separable::<LinearLight>(),
        BlendMode::PinLight => work.separable::<PinLight>(),
        BlendMode::HardMix => work.separable::<HardMix>(),
        BlendMode::Difference => work.separable::<Difference>(),
        BlendMode::Exclusion => work.separable::<Exclusion>(),
        BlendMode::Subtract => work.separable::<Subtract>(),
        BlendMode::Divide => work.separable::<Divide>(),
        BlendMode::Dissolve
        | BlendMode::DarkerColor
        | BlendMode::LighterColor
        | BlendMode::Hue
        | BlendMode::Saturation
        | BlendMode::Color
        | BlendMode::Luminosity => work.per_pixel(),
    }
}

fn nonseparable(mode: BlendMode, cb: [f32; 3], cs: [f32; 3]) -> [f32; 3] {
    let mode = match mode {
        BlendMode::Hue => Mixing::HslHue,
        BlendMode::Saturation => Mixing::HslSaturation,
        BlendMode::Color => Mixing::HslColor,
        BlendMode::Luminosity => Mixing::HslLuminosity,
        _ => return cs,
    };
    in_gamut(mode.mix(cb, cs))
}

pub(crate) fn with_luminosity(color: [f32; 3], target: f32) -> [f32; 3] {
    in_gamut(set_luminosity(color, target))
}

fn in_gamut(color: [f32; 3]) -> [f32; 3] {
    color.map(|value| value.clamp(0.0, 1.0))
}

pub(crate) fn blend(mode: BlendMode, space: &Space, cb: &[f32], cs: &[f32], out: &mut [f32]) {
    let channels = space.channels();
    match mode {
        BlendMode::DarkerColor | BlendMode::LighterColor => {
            let lightness = |pixel: &[f32]| match space.kind {
                SpaceKind::Cmyk => luminosity([
                    pixel[0] * pixel[3],
                    pixel[1] * pixel[3],
                    pixel[2] * pixel[3],
                ]),
                SpaceKind::Gray => pixel[0],
                _ => luminosity([pixel[0], pixel[1], pixel[2]]),
            };
            let source_darker = lightness(cs) < lightness(cb);
            let pick_source = if mode == BlendMode::DarkerColor {
                source_darker
            } else {
                lightness(cs) > lightness(cb)
            };
            out[..channels].copy_from_slice(if pick_source {
                &cs[..channels]
            } else {
                &cb[..channels]
            });
        }
        BlendMode::Hue | BlendMode::Saturation | BlendMode::Color | BlendMode::Luminosity => {
            if channels < 3 {
                out[..channels].copy_from_slice(&cs[..channels]);
                return;
            }
            let result = nonseparable(mode, [cb[0], cb[1], cb[2]], [cs[0], cs[1], cs[2]]);
            out[..3].copy_from_slice(&result);
            if channels == 4 {
                out[3] = if mode == BlendMode::Luminosity {
                    cs[3]
                } else {
                    cb[3]
                };
            }
        }
        _ => out[..channels].copy_from_slice(&cs[..channels]),
    }
}

pub(crate) fn dissolve_visible(x: i32, y: i32, alpha: f32) -> bool {
    let mut hash = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77);
    hash ^= hash >> 15;
    hash = hash.wrapping_mul(0x2c1b_3c6d);
    hash ^= hash >> 12;
    (hash as f32 / u32::MAX as f32) < alpha
}
