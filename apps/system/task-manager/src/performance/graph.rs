pub(crate) fn unit(samples: &[f32], scale: f32) -> impl Iterator<Item = f32> + '_ {
    samples.iter().map(move |value| match scale > 0.0 {
        true => value / scale,
        false => 0.0,
    })
}
