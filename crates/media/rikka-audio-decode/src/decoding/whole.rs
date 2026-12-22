use crate::decoding::input::Input;
use crate::decoding::pipeline::Pipeline;
use crate::error::Result;
use crate::sound::Sound;

pub(crate) fn decode_all(input: Input) -> Result<Sound> {
    let mut decoder = Pipeline::open(input)?;
    let info = *decoder.info();
    let claimed = info.frames.map_or_else(
        || {
            let duration = info.duration.unwrap_or_default();
            (duration.as_secs_f64() * f64::from(info.sample_rate)) as usize
        },
        |frames| usize::try_from(frames).unwrap_or(usize::MAX),
    );
    let claimed = claimed.saturating_mul(usize::from(info.channels.max(1)));
    let mut samples = Vec::new();
    if let Err(error) = samples.try_reserve_exact(claimed) {
        tracing::debug!("growing as decoded instead of the claimed {claimed} samples: {error}");
    }
    while decoder.next(&mut samples)? {}
    samples.shrink_to_fit();
    Ok(Sound::from_samples(
        samples,
        info.channels.max(1),
        info.sample_rate,
    ))
}
