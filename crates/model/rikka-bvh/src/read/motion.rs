use std::mem::size_of;

use rikka_model_core::{Error, ImportCtx, Result, Warning};

use super::tokens::Tokens;

const SHORTEST_VALUE: usize = 2;

const FRAMES_PER_CHECKPOINT: usize = 4096;

pub(super) const FALLBACK_FRAME_TIME: f64 = 1.0 / 30.0;

#[derive(Clone, Debug)]
pub(super) struct Motion {
    pub frame_time: f64,
    pub frames: usize,
    pub values: Vec<f32>,
}

pub(super) fn parse(
    tokens: &mut Tokens<'_>,
    channels: usize,
    tracks: usize,
    ctx: &mut ImportCtx<'_>,
) -> Result<Motion> {
    tokens.label("Frames")?;
    let declared: u64 = tokens.value("a frame count")?;
    tokens.expect("Frame")?;
    tokens.label("Time")?;
    let frame_time: f64 = tokens.value("a frame time")?;
    let frame_time = match (frame_time.is_finite() && frame_time > 0.0, declared > 1) {
        (true, _) => frame_time,
        (false, false) => FALLBACK_FRAME_TIME,
        (false, true) => {
            return Err(Error::Damaged(format!(
                "line {}: the frame time {frame_time} is not positive",
                tokens.line()
            )));
        }
    };
    if channels == 0 {
        return Ok(Motion {
            frame_time,
            frames: 0,
            values: Vec::new(),
        });
    }

    let fitting = (tokens.remaining() / (SHORTEST_VALUE * channels)) as u64;
    let capacity = declared.min(fitting) as usize * channels;
    ctx.charge((capacity * size_of::<f32>()) as u64)?;
    let mut values = Vec::with_capacity(capacity);
    let mut frames = 0;
    'frames: while (frames as u64) < declared {
        ctx.charge_keyframes(tracks)?;
        let start = values.len();
        for _ in 0..channels {
            let Some(word) = tokens.next() else {
                values.truncate(start);
                break 'frames;
            };
            let value = std::str::from_utf8(word)
                .ok()
                .and_then(|word| word.parse::<f32>().ok())
                .filter(|value| value.is_finite())
                .ok_or_else(|| tokens.damaged("expected a finite channel value", Some(word)))?;
            values.push(value);
        }
        frames += 1;
        if frames % FRAMES_PER_CHECKPOINT == 0 {
            ctx.checkpoint()?;
        }
    }
    if (frames as u64) < declared {
        ctx.warn(Warning::Repaired(format!(
            "the file ends after {frames} of {declared} frames"
        )));
    }
    if tokens.next().is_some() {
        ctx.warn(Warning::Repaired(
            "ignoring values after the last frame".to_owned(),
        ));
    }
    Ok(Motion {
        frame_time,
        frames,
        values,
    })
}
