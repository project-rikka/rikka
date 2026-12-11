pub const MAX_CHANNELS: usize = 16;

pub(crate) const MAX_BLOCK_FRAMES: usize = 1024;

pub(crate) const TAPS: usize = 4;

pub(crate) type Frame = [f32; MAX_CHANNELS];

#[inline]
pub(crate) fn interpolate(taps: [&[f32]; TAPS], t: f32, out: &mut [f32]) {
    let [xm1, x0, x1, x2] = taps;
    for (channel, value) in out.iter_mut().enumerate() {
        *value = hermite(xm1[channel], x0[channel], x1[channel], x2[channel], t);
    }
}

#[inline]
fn hermite(xm1: f32, x0: f32, x1: f32, x2: f32, t: f32) -> f32 {
    let c1 = 0.5 * (x1 - xm1);
    let c2 = xm1 - 2.5 * x0 + 2.0 * x1 - 0.5 * x2;
    let c3 = 0.5 * (x2 - xm1) + 1.5 * (x0 - x1);
    ((c3 * t + c2) * t + c1) * t + x0
}
