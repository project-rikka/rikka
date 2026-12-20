use rikka_audio_decode::WavDepth;
use rikka_video::SoundFormat;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Audio {
    pub codec: SoundFormat,
    pub depth: WavDepth,
    pub sample_rate: u32,
    pub bitrate: u32,
}

pub const AAC_BITRATES: [u32; 4] = [128, 192, 256, 320];

impl Audio {
    pub const DEPTHS: [WavDepth; 2] = [WavDepth::Pcm16, WavDepth::Pcm24];
    pub const SAMPLE_RATES: [u32; 3] = [44_100, 48_000, 96_000];
}

impl Default for Audio {
    fn default() -> Audio {
        Audio {
            codec: SoundFormat::Wav,
            depth: WavDepth::Pcm24,
            sample_rate: 48_000,
            bitrate: 256,
        }
    }
}
