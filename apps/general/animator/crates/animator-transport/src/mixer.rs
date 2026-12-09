use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use animator_sound::{Arrangement, Listening, Placement, SoundTrack, TrackId};
use glam::Vec3;
use rikka_spatial_audio::{
    Hrtf, Input, QUANTUM, SpatialPlacement, SpatialVoice, StereoPlacement, StereoVoice,
};

use crate::media::Media;

pub const MIX_RATE: u32 = 48_000;
pub const MIX_CHANNELS: u16 = 2;

const RATE: f64 = MIX_RATE as f64;
const GRID: u64 = QUANTUM as u64;

pub fn shipped_hrtf() -> Option<Hrtf> {
    static SHIPPED: OnceLock<Option<Hrtf>> = OnceLock::new();
    SHIPPED
        .get_or_init(|| match Hrtf::shipped(MIX_RATE) {
            Ok(hrtf) => Some(hrtf),
            Err(error) => {
                tracing::warn!(%error, "binaural rendering unavailable");
                None
            }
        })
        .clone()
}

#[must_use]
pub fn sample_of(time: f64) -> u64 {
    (time.max(0.0) * RATE).round() as u64
}

#[must_use]
pub fn time_of_sample(sample: u64) -> f64 {
    sample as f64 / RATE
}

pub struct Mixer {
    hrtf: Option<Hrtf>,
    arrangement: Arc<Arrangement>,
    strips: Vec<Strip>,
    media: Vec<(PathBuf, Arc<Media>)>,
    next: Option<u64>,
    scratch: Scratch,
    master_peak: f32,
}

struct Scratch {
    input: Vec<f32>,
    gains: Vec<f32>,
    strip: Vec<f32>,
    silence: Vec<f32>,
    discard: Vec<f32>,
}

struct Strip {
    track: Arc<SoundTrack>,
    audible: bool,
    voice: Voice,
    sources: Vec<Option<Arc<Media>>>,
    stereo: bool,
    primed: bool,
    peak: f32,
}

enum Voice {
    Stereo(StereoVoice),
    Spatial(Box<SpatialVoice>),
}

impl Voice {
    fn new(placement: &Placement, hrtf: Option<&Hrtf>) -> Self {
        match placement {
            Placement::Stereo(_) => Self::Stereo(StereoVoice::new()),
            Placement::Spatial(_) => Self::Spatial(Box::new(SpatialVoice::new(hrtf.cloned()))),
        }
    }

    fn fits(&self, placement: &Placement) -> bool {
        matches!(
            (self, placement),
            (Self::Stereo(_), Placement::Stereo(_)) | (Self::Spatial(_), Placement::Spatial(_))
        )
    }

    fn reset(&mut self) {
        match self {
            Self::Stereo(voice) => voice.reset(),
            Self::Spatial(voice) => voice.reset(),
        }
    }

    fn mix(&mut self, input: Input<'_>, output: &mut [f32], placement: &Placed) {
        match (self, placement) {
            (Self::Stereo(voice), Placed::Stereo(placement)) => voice.mix(input, output, placement),
            (Self::Spatial(voice), Placed::Spatial(placement)) => {
                voice.mix(input, output, placement);
            }
            (Self::Stereo(_) | Self::Spatial(_), _) => {}
        }
    }
}

enum Placed {
    Stereo(StereoPlacement),
    Spatial(SpatialPlacement),
}

impl Mixer {
    #[must_use]
    pub fn new(hrtf: Option<Hrtf>) -> Self {
        let wide = 2 * QUANTUM;
        Self {
            hrtf,
            arrangement: Arc::default(),
            strips: Vec::new(),
            media: Vec::new(),
            next: None,
            scratch: Scratch {
                input: vec![0.0; wide],
                gains: vec![0.0; QUANTUM],
                strip: vec![0.0; wide],
                silence: vec![0.0; wide],
                discard: vec![0.0; wide],
            },
            master_peak: 0.0,
        }
    }

    pub fn set_arrangement(&mut self, arrangement: Arc<Arrangement>) {
        let mut held = std::mem::take(&mut self.strips);
        self.strips = arrangement
            .tracks()
            .iter()
            .map(|track| {
                let audible = arrangement.is_audible(track);
                let kept = held
                    .iter()
                    .position(|strip| strip.track.id() == track.id())
                    .map(|at| held.swap_remove(at))
                    .filter(|strip| strip.voice.fits(track.placement()));
                let (voice, stereo, primed) = match kept {
                    Some(strip) => (
                        strip.voice,
                        strip.stereo,
                        strip.primed && strip.audible && audible,
                    ),
                    None => (
                        Voice::new(track.placement(), self.hrtf.as_ref()),
                        false,
                        false,
                    ),
                };
                let mut strip = Strip {
                    track: Arc::clone(track),
                    audible,
                    voice,
                    sources: Vec::new(),
                    stereo,
                    primed,
                    peak: 0.0,
                };
                strip.resolve(&self.media);
                strip
            })
            .collect();
        let used = arrangement.media();
        self.media.retain(|(path, _)| used.contains(path.as_path()));
        self.arrangement = arrangement;
    }

    pub fn add_media(&mut self, path: &Path, media: Arc<Media>) {
        match self.media.iter_mut().find(|(held, _)| held == path) {
            Some((_, slot)) => *slot = media,
            None => self.media.push((path.to_path_buf(), media)),
        }
        for strip in &mut self.strips {
            if strip.track.clips().iter().any(|clip| clip.media() == path) {
                strip.resolve(&self.media);
            }
        }
    }

    pub fn interrupt(&mut self) {
        self.next = None;
    }

    pub fn render(&mut self, start: u64, listening: &dyn Listening, out: &mut [f32]) {
        out.fill(0.0);
        if self.next != Some(start) {
            for strip in &mut self.strips {
                strip.primed = false;
            }
        }
        for strip in &mut self.strips {
            strip.peak = 0.0;
        }
        let frames = (out.len() / 2) as u64;
        let end = start + frames;
        let mut at = start;
        while at < end {
            let quantum = at / GRID * GRID;
            let stop = (quantum + GRID).min(end);
            let range = (2 * (at - start)) as usize..(2 * (stop - start)) as usize;
            self.render_quantum(quantum, at, stop, listening, &mut out[range]);
            at = stop;
        }
        self.next = Some(end);
        self.master_peak = peak(out);
    }

    pub fn peaks(&self) -> impl Iterator<Item = (TrackId, f32)> + '_ {
        self.strips
            .iter()
            .map(|strip| (strip.track.id(), strip.peak))
    }

    #[must_use]
    pub fn master_peak(&self) -> f32 {
        self.master_peak
    }

    fn render_quantum(
        &mut self,
        quantum: u64,
        from: u64,
        to: u64,
        listening: &dyn Listening,
        out: &mut [f32],
    ) {
        let time = time_of_sample(quantum);
        let offset = (from - quantum) as usize;
        let length = (to - from) as usize;
        let panning = self.arrangement.rendering().panning();
        let Self {
            strips, scratch, ..
        } = self;
        for strip in strips.iter_mut().filter(|strip| strip.audible) {
            let levels = strip.track.levels_at_time(time);
            let attenuation = *strip.track.placement().attenuation();
            let placed = match strip.track.placement() {
                Placement::Stereo(_) => Placed::Stereo(StereoPlacement {
                    pan: levels.pan,
                    distance: levels.distance,
                    attenuation,
                    gain: levels.gain(),
                }),
                Placement::Spatial(_) => Placed::Spatial(SpatialPlacement {
                    position: strip
                        .track
                        .heard_position(&levels, listening, time)
                        .map_or(Vec3::NEG_Z, |position| {
                            Vec3::new(position.x, position.y, position.z)
                        }),
                    attenuation,
                    gain: levels.gain(),
                    panning,
                }),
            };
            strip.gather(quantum, scratch);
            let stereo = strip.stereo;
            if !strip.primed {
                strip.voice.reset();
                if offset > 0 {
                    strip.voice.mix(
                        framed(&scratch.silence, stereo, 0, offset),
                        &mut scratch.discard[..2 * offset],
                        &placed,
                    );
                }
                strip.primed = true;
            }
            let mixed = &mut scratch.strip[..2 * length];
            mixed.fill(0.0);
            strip.voice.mix(
                framed(&scratch.input, stereo, offset, length),
                mixed,
                &placed,
            );
            strip.peak = strip.peak.max(peak(mixed));
            for (sum, sample) in out.iter_mut().zip(mixed.iter()) {
                *sum += sample;
            }
        }
    }
}

impl Strip {
    fn resolve(&mut self, media: &[(PathBuf, Arc<Media>)]) {
        self.sources = self
            .track
            .clips()
            .iter()
            .map(|clip| {
                media
                    .iter()
                    .find(|(path, _)| path == clip.media())
                    .map(|(_, media)| Arc::clone(media))
            })
            .collect();
        let stereo = !self.track.placement().is_spatial()
            && self.sources.iter().flatten().any(|media| media.is_stereo());
        if stereo != self.stereo {
            self.stereo = stereo;
            self.primed = false;
        }
    }

    fn gather(&self, quantum: u64, scratch: &mut Scratch) {
        let width = if self.stereo { 2 } else { 1 };
        let input = &mut scratch.input[..width * QUANTUM];
        input.fill(0.0);
        let start = time_of_sample(quantum);
        let end = time_of_sample(quantum + GRID);
        let clips = self.track.clips();
        let first = clips.partition_point(|clip| clip.end() <= start);
        for (index, clip) in clips
            .iter()
            .enumerate()
            .skip(first)
            .take_while(|(_, clip)| clip.start() < end)
        {
            let Some(media) = self.sources.get(index).and_then(Option::as_ref) else {
                continue;
            };
            clip.fill_gains(start, RATE, &mut scratch.gains);
            let shift =
                (clip.source_in() * RATE).round() as i64 - (clip.start() * RATE).round() as i64;
            let frames = media.frames() as i64;
            let samples = media.samples();
            for (frame, gain) in scratch.gains.iter().enumerate() {
                if *gain == 0.0 {
                    continue;
                }
                let at = quantum as i64 + frame as i64 + shift;
                if at < 0 || at >= frames {
                    continue;
                }
                let at = at as usize;
                match (media.is_stereo(), self.stereo) {
                    (false, false) => input[frame] += samples[at] * gain,
                    (false, true) => {
                        let sample = samples[at] * gain;
                        input[2 * frame] += sample;
                        input[2 * frame + 1] += sample;
                    }
                    (true, true) => {
                        input[2 * frame] += samples[2 * at] * gain;
                        input[2 * frame + 1] += samples[2 * at + 1] * gain;
                    }
                    (true, false) => {
                        input[frame] += 0.5 * (samples[2 * at] + samples[2 * at + 1]) * gain;
                    }
                }
            }
        }
    }
}

fn framed(samples: &[f32], stereo: bool, from: usize, length: usize) -> Input<'_> {
    match stereo {
        true => Input::Stereo(&samples[2 * from..2 * (from + length)]),
        false => Input::Mono(&samples[from..from + length]),
    }
}

fn peak(samples: &[f32]) -> f32 {
    samples
        .iter()
        .fold(0.0f32, |loudest, sample| loudest.max(sample.abs()))
}

impl std::fmt::Debug for Mixer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Mixer")
            .field("strips", &self.strips.len())
            .field("media", &self.media.len())
            .field("binaural", &self.hrtf.is_some())
            .finish_non_exhaustive()
    }
}
