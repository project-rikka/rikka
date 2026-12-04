use rikka_simd::{Float, Level, Simd, Vector};

pub(crate) const TAP_ALIGNMENT: usize = 32;

pub(crate) fn convolve(level: Level, taps: &[f32], history: &[f32], output: &mut [f32]) {
    debug_assert!(taps.len().is_multiple_of(TAP_ALIGNMENT));
    debug_assert!(history.len() >= taps.len() - 1 + output.len());
    rikka_simd::dispatch!(level, simd => each(simd, taps, history, output));
}

#[inline(always)]
fn each<S: Simd>(_: S, taps: &[f32], history: &[f32], output: &mut [f32]) {
    for (start, sample) in output.iter_mut().enumerate() {
        *sample = dot::<S>(taps, &history[start..start + taps.len()]);
    }
}

#[inline(always)]
fn dot<S: Simd>(taps: &[f32], window: &[f32]) -> f32 {
    let mut chains = [S::F32x8::default(); 4];
    let (taps, _) = taps.as_chunks::<TAP_ALIGNMENT>();
    let (window, _) = window.as_chunks::<TAP_ALIGNMENT>();
    for (taps, window) in taps.iter().zip(window) {
        for (lane, chain) in chains.iter_mut().enumerate() {
            let at = lane * 8;
            *chain += S::F32x8::load(&taps[at..]) * S::F32x8::load(&window[at..]);
        }
    }
    let [a, b, c, d] = chains;
    ((a + b) + (c + d)).reduce_add()
}
