use crate::frame::{TAPS, interpolate};
use crate::play_params::PlayParams;
use crate::step::{Position, Step};
use crate::time::duration_to_frames;
use rikka_audio_decode::Sound;

#[derive(Debug)]
pub struct BufferedSource {
    sound: Sound,
    position: Position,
    channels: usize,
    frames: u64,
}

impl BufferedSource {
    #[must_use]
    pub fn new(sound: Sound, params: &PlayParams) -> Self {
        let frames = sound.frames().min(u64::from(u32::MAX));
        let rate = sound.sample_rate().max(1);
        let start_frame = params
            .start_at
            .map_or(0, |start| duration_to_frames(start, rate));
        BufferedSource {
            channels: usize::from(sound.channels().max(1)),
            sound,
            position: Position::at_frame(start_frame.min(frames)),
            frames,
        }
    }

    pub(crate) fn channels(&self) -> usize {
        self.channels
    }

    pub(crate) fn position_frames(&self) -> u64 {
        self.position.frame()
    }

    pub(crate) fn seek(&mut self, frame: u64) -> u64 {
        let frame = frame.min(self.frames);
        self.position = Position::at_frame(frame);
        frame
    }

    pub(crate) fn fill(&mut self, step: Step, looping: bool, block: &mut [f32]) -> usize {
        if self.frames == 0 {
            return 0;
        }
        let channels = self.channels;
        let wanted = block.len() / channels;
        let length = Position::at_frame(self.frames);
        let samples = self.sound.samples();
        let mut produced = 0;
        while produced < wanted {
            if self.position >= length {
                if !looping {
                    break;
                }
                self.position = self.position.wrapped(length);
            }
            let at = self.position.frame() as usize;
            if step == Step::ONE && self.position.is_whole() {
                let run = (wanted - produced).min(self.frames as usize - at);
                block[produced * channels..(produced + run) * channels]
                    .copy_from_slice(&samples[at * channels..(at + run) * channels]);
                self.position = self.position.plus_frames(run);
                produced += run;
                continue;
            }
            let taps: [&[f32]; TAPS] = std::array::from_fn(|tap| {
                let start = self.wrap(at as i64 + tap as i64 - 1, looping) * channels;
                &samples[start..start + channels]
            });
            interpolate(
                taps,
                self.position.fraction(),
                &mut block[produced * channels..(produced + 1) * channels],
            );
            self.position = self.position.advanced(step);
            produced += 1;
        }
        produced
    }

    fn wrap(&self, index: i64, looping: bool) -> usize {
        let end = self.frames as i64;
        let index = if looping && index >= end {
            index - end
        } else {
            index
        };
        index.clamp(0, end - 1) as usize
    }
}
