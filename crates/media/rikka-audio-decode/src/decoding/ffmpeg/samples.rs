use rikka_ffmpeg::Frame;
use rikka_ffmpeg::avcodec::{
    AV_SAMPLE_FMT_DBL, AV_SAMPLE_FMT_DBLP, AV_SAMPLE_FMT_FLT, AV_SAMPLE_FMT_FLTP,
    AV_SAMPLE_FMT_S16, AV_SAMPLE_FMT_S16P, AV_SAMPLE_FMT_S32, AV_SAMPLE_FMT_S32P,
    AV_SAMPLE_FMT_S64, AV_SAMPLE_FMT_S64P, AV_SAMPLE_FMT_U8, AV_SAMPLE_FMT_U8P,
};

use crate::error::{Error, Result};

#[derive(Clone, Copy)]
enum Kind {
    U8,
    S16,
    S32,
    S64,
    F32,
    F64,
}

#[derive(Clone, Copy)]
struct Planes {
    data: *const *mut u8,
    channels: usize,
    frames: usize,
    planar: bool,
}

impl Planes {
    fn spread<const W: usize>(self, out: &mut [f32], read: impl Fn([u8; W]) -> f32) {
        if !self.planar {
            let packed =
                unsafe { std::slice::from_raw_parts(*self.data, self.frames * self.channels * W) };
            for (target, sample) in out.iter_mut().zip(packed.as_chunks::<W>().0) {
                *target = read(*sample);
            }
            return;
        }
        for channel in 0..self.channels {
            let plane =
                unsafe { std::slice::from_raw_parts(*self.data.add(channel), self.frames * W) };
            let targets = out[channel..].iter_mut().step_by(self.channels);
            for (target, sample) in targets.zip(plane.as_chunks::<W>().0) {
                *target = read(*sample);
            }
        }
    }
}

pub(crate) fn interleave(frame: &Frame, out: &mut Vec<f32>) -> Result<()> {
    let (kind, planar) = match frame.format() {
        AV_SAMPLE_FMT_U8 => (Kind::U8, false),
        AV_SAMPLE_FMT_S16 => (Kind::S16, false),
        AV_SAMPLE_FMT_S32 => (Kind::S32, false),
        AV_SAMPLE_FMT_S64 => (Kind::S64, false),
        AV_SAMPLE_FMT_FLT => (Kind::F32, false),
        AV_SAMPLE_FMT_DBL => (Kind::F64, false),
        AV_SAMPLE_FMT_U8P => (Kind::U8, true),
        AV_SAMPLE_FMT_S16P => (Kind::S16, true),
        AV_SAMPLE_FMT_S32P => (Kind::S32, true),
        AV_SAMPLE_FMT_S64P => (Kind::S64, true),
        AV_SAMPLE_FMT_FLTP => (Kind::F32, true),
        AV_SAMPLE_FMT_DBLP => (Kind::F64, true),
        other => return Err(Error::SampleFormat(other)),
    };
    let planes = Planes {
        data: frame.extended_data(),
        channels: frame.channels(),
        frames: frame.samples(),
        planar,
    };
    if planes.frames == 0 || planes.channels == 0 || planes.data.is_null() {
        return Ok(());
    }
    let start = out.len();
    out.resize(start + planes.frames * planes.channels, 0.0);
    let out = &mut out[start..];
    match kind {
        Kind::U8 => planes.spread(out, |[sample]: [u8; 1]| (f32::from(sample) - 128.0) / 128.0),
        Kind::S16 => planes.spread(out, |sample| {
            f32::from(i16::from_ne_bytes(sample)) / 32_768.0
        }),
        Kind::S32 => planes.spread(out, |sample| {
            (f64::from(i32::from_ne_bytes(sample)) / 2_147_483_648.0) as f32
        }),
        Kind::S64 => planes.spread(out, |sample| {
            (i64::from_ne_bytes(sample) as f64 / 9_223_372_036_854_775_808.0) as f32
        }),
        Kind::F32 => planes.spread(out, f32::from_ne_bytes),
        Kind::F64 => planes.spread(out, |sample| f64::from_ne_bytes(sample) as f32),
    }
    Ok(())
}
