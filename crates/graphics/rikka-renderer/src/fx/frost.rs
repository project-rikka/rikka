use std::sync::LazyLock;

use rikka_colorimetry::TransferFunction;
use rikka_types::{Frost, LuminanceBound, srgb};

use crate::fx::effect::{BackdropPass, BackdropShader, PassExtent, PassList};

static FROST_SHADER: LazyLock<BackdropShader> =
    LazyLock::new(|| BackdropShader::builtin(shaders::FROST_FRAG, "rikka.fx.frost"));

const BLACK: f32 = 0.0;

const WHITE: f32 = 1.0;

const LEAST_ROOM: f32 = 1.0e-3;

const ENCODING_AT: usize = 3;

pub(crate) fn tone(frost: Frost, list: &mut PassList) {
    let scale = list.passes.last().map_or(1.0, |pass| pass.scale);
    let (anchor, bound) = match frost.bound() {
        LuminanceBound::AtLeast(luminance) => (WHITE, lightness(luminance)),
        LuminanceBound::AtMost(luminance) => (BLACK, lightness(luminance)),
    };
    let room = (anchor - bound).abs().max(LEAST_ROOM);
    list.push(
        BackdropPass::new(FROST_SHADER.clone())
            .params(&[anchor, room, frost.saturation()])
            .scale(scale)
            .encoding_at(ENCODING_AT)
            .extent(PassExtent::Plan),
    );
}

fn lightness(luminance: f32) -> f32 {
    let encoded = srgb::from_linear_f64(f64::from(luminance));
    TransferFunction::GAMMA22.decode(encoded).cbrt() as f32
}

pub(crate) fn shader() -> BackdropShader {
    FROST_SHADER.clone()
}
