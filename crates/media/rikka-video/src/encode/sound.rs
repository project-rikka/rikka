use std::path::Path;
use std::time::Duration;

use crate::audio::{AudioConfig, AudioTrack};
use crate::error::Result;
use crate::export::SoundFormat;
use rikka_audio_decode::{WavDepth, WavWriter};
use rikka_ffmpeg::OutputContext;
use rikka_video_core::init;

pub struct AudioEncoder {
    track: Box<AudioTrack>,
    output: OutputContext,
    config: AudioConfig,
    frames: u64,
}

impl AudioEncoder {
    pub fn new(path: impl AsRef<Path>, config: AudioConfig) -> Result<Self> {
        init::ensure()?;
        let mut output = OutputContext::create(path.as_ref())?;
        let track = Box::new(AudioTrack::open(&output, config)?);
        let faststart = output.is_quicktime();
        output.write_header(faststart)?;
        Ok(Self {
            track,
            output,
            config,
            frames: 0,
        })
    }

    pub fn push(&mut self, samples: &[f32]) -> Result<()> {
        self.track.push(&mut self.output, samples)?;
        self.frames += (samples.len() / usize::from(self.config.channels().max(1))) as u64;
        Ok(())
    }

    pub fn finish(mut self) -> Result<Duration> {
        self.track.finish(&mut self.output)?;
        self.output.write_trailer()?;
        Ok(Duration::from_secs_f64(
            self.frames as f64 / f64::from(self.config.sample_rate().max(1)),
        ))
    }
}

impl std::fmt::Debug for AudioEncoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AudioEncoder")
            .field("config", &self.config)
            .field("frames", &self.frames)
            .finish_non_exhaustive()
    }
}

/// A sound file being written: uncompressed WAV or AAC in an `.m4a` container.
pub enum AudioSink {
    Wav(WavWriter),
    Aac(AudioEncoder),
}

impl AudioSink {
    /// Creates `path` in `format` for `config`'s rate and channels; `depth` applies to WAV and
    /// the bitrate of `config` to AAC.
    pub fn create(
        path: impl AsRef<Path>,
        format: SoundFormat,
        config: AudioConfig,
        depth: WavDepth,
    ) -> Result<AudioSink> {
        Ok(match format {
            SoundFormat::Wav => AudioSink::Wav(WavWriter::create(
                path,
                config.sample_rate(),
                config.channels(),
                depth,
            )?),
            SoundFormat::Aac => AudioSink::Aac(AudioEncoder::new(path, config)?),
        })
    }

    /// Appends interleaved samples.
    pub fn write(&mut self, samples: &[f32]) -> Result<()> {
        match self {
            AudioSink::Wav(writer) => writer.write(samples)?,
            AudioSink::Aac(encoder) => encoder.push(samples)?,
        }
        Ok(())
    }

    /// Completes the file.
    pub fn finish(self) -> Result<()> {
        match self {
            AudioSink::Wav(writer) => writer.finish()?,
            AudioSink::Aac(encoder) => {
                encoder.finish()?;
            }
        }
        Ok(())
    }
}

impl std::fmt::Debug for AudioSink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AudioSink").finish_non_exhaustive()
    }
}
