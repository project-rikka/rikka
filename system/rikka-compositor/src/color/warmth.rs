use rikka_colorimetry::{BlendSpace, TransferFunction};
use rikka_compositor_kms::GammaRamp;
use rikka_compositor_night_light::gains;

pub(crate) fn warmth_ramp(space: &BlendSpace, kelvin: f64, size: u32) -> GammaRamp {
    let transfer = match space {
        BlendSpace::Sdr => TransferFunction::GAMMA22,
        BlendSpace::Hdr(_) => TransferFunction::Pq,
    };
    let gains = gains(kelvin, &space.primaries());
    GammaRamp::from_fn(size, |level| {
        let linear = transfer.decode(level);
        gains.map(|gain| transfer.encode(linear * gain))
    })
}
