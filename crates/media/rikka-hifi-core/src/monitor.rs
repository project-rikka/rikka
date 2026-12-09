use crate::dsd_pcm::DsdToPcm;
use crate::plan::{Carriage, Plan};
use crate::sample_format::SampleFormat;

const SAMPLE: usize = size_of::<f32>();
const DOP_BITS: u32 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Framing {
    Plain,
    Monitored,
}

impl Framing {
    #[must_use]
    pub fn frame_bytes(self, plan: &Plan) -> usize {
        match self {
            Framing::Plain => plan.frame_bytes(),
            Framing::Monitored => Monitor::new(plan).frame_bytes(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Packing {
    Dop,
    Native,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Carried {
    Pcm,
    Dsd {
        packing: Packing,
        format: SampleFormat,
        dsd_rate: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Monitor {
    carried: Carried,
    channels: u16,
    output_frame: usize,
    output_rate: u32,
    rate: u32,
    output_frames_per_frame: u32,
}

impl Monitor {
    #[must_use]
    pub fn new(plan: &Plan) -> Monitor {
        let channels = plan.channels.max(1);
        let output_frame = plan.frame_bytes();
        let (packing, bits) = match plan.carriage {
            Carriage::Pcm | Carriage::DsdToPcm => {
                return Monitor {
                    carried: Carried::Pcm,
                    channels,
                    output_frame,
                    output_rate: plan.rate,
                    rate: plan.rate,
                    output_frames_per_frame: 1,
                };
            }
            Carriage::Dop => (Packing::Dop, DOP_BITS),
            Carriage::NativeDsd => (Packing::Native, plan.format.bytes() as u32 * 8),
        };
        let dsd_rate = plan.rate * bits;
        let rate = DsdToPcm::pcm_rate(dsd_rate);
        Monitor {
            carried: Carried::Dsd {
                packing,
                format: plan.format,
                dsd_rate,
            },
            channels,
            output_frame,
            output_rate: plan.rate,
            rate,
            output_frames_per_frame: (dsd_rate / rate / bits).max(1),
        }
    }

    #[must_use]
    pub fn rate(&self) -> u32 {
        self.rate
    }

    #[must_use]
    pub fn channels(&self) -> u16 {
        self.channels
    }

    #[must_use]
    pub fn output_rate(&self) -> u32 {
        self.output_rate
    }

    #[must_use]
    pub fn frame_bytes(&self) -> usize {
        self.output_frame + self.slot_bytes()
    }

    #[must_use]
    pub fn slot_bytes(&self) -> usize {
        match self.carried {
            Carried::Pcm => usize::from(self.channels) * SAMPLE,
            Carried::Dsd { .. } => 0,
        }
    }

    #[must_use]
    pub fn unit_bytes(&self) -> usize {
        match self.slot_bytes() {
            0 => self.output_frame,
            slot => slot,
        }
    }

    #[must_use]
    pub fn output_frames_per_frame(&self) -> u32 {
        self.output_frames_per_frame
    }

    #[must_use]
    pub fn decoder(&self, most_units: usize) -> MonitorDecoder {
        let channels = usize::from(self.channels);
        let most_units = most_units.max(1);
        let (decoding, decoded) = match self.carried {
            Carried::Pcm => (Decoding::Pcm, most_units * channels),
            Carried::Dsd {
                packing,
                format,
                dsd_rate,
            } => {
                let unpacking = match packing {
                    Packing::Dop => Unpacking::dop(format),
                    Packing::Native => Unpacking::native(format),
                };
                let converter = DsdToPcm::new(dsd_rate, self.channels);
                let steps = most_units * unpacking.steps();
                let decoded = converter.most_samples(steps);
                let decoding = Decoding::Dsd {
                    unpacking,
                    converter,
                    dsd: Vec::with_capacity(steps * channels),
                };
                (decoding, decoded)
            }
        };
        MonitorDecoder {
            channels,
            unit: self.unit_bytes(),
            most_units,
            decoding,
            decoded: Vec::with_capacity(decoded),
        }
    }
}

#[derive(Debug, Clone)]
pub struct MonitorDecoder {
    channels: usize,
    unit: usize,
    most_units: usize,
    decoding: Decoding,
    decoded: Vec<f32>,
}

#[derive(Debug, Clone)]
enum Decoding {
    Pcm,
    Dsd {
        unpacking: Unpacking,
        converter: DsdToPcm,
        dsd: Vec<u8>,
    },
}

#[derive(Debug, Clone, Copy)]
enum Unpacking {
    Dop {
        stride: usize,
        older: usize,
        newer: usize,
    },
    Native {
        width: usize,
        big_endian: bool,
    },
}

impl Unpacking {
    fn dop(format: SampleFormat) -> Unpacking {
        let (newer, older) = match format {
            SampleFormat::S32 => (1, 2),
            _ => (0, 1),
        };
        Unpacking::Dop {
            stride: format.bytes(),
            older,
            newer,
        }
    }

    fn native(format: SampleFormat) -> Unpacking {
        Unpacking::Native {
            width: format.bytes(),
            big_endian: matches!(
                format,
                SampleFormat::Dsd8 | SampleFormat::Dsd16Be | SampleFormat::Dsd32Be
            ),
        }
    }

    fn steps(self) -> usize {
        match self {
            Unpacking::Dop { .. } => 2,
            Unpacking::Native { width, .. } => width,
        }
    }

    fn unpack(self, frame: &[u8], channels: usize, dsd: &mut Vec<u8>) {
        let base = dsd.len();
        match self {
            Unpacking::Dop {
                stride,
                older,
                newer,
            } => {
                dsd.resize(base + 2 * channels, 0);
                for channel in 0..channels {
                    let word = &frame[channel * stride..];
                    dsd[base + channel] = word[older];
                    dsd[base + channels + channel] = word[newer];
                }
            }
            Unpacking::Native { width, big_endian } => {
                dsd.resize(base + width * channels, 0);
                for channel in 0..channels {
                    for slot in 0..width {
                        let age = if big_endian { slot } else { width - 1 - slot };
                        dsd[base + age * channels + channel] = frame[channel * width + slot];
                    }
                }
            }
        }
    }
}

impl MonitorDecoder {
    pub fn decode(&mut self, units: &[u8], mut heard: impl FnMut(&[f32])) {
        let whole = units.len() / self.unit * self.unit;
        for chunk in units[..whole].chunks(self.most_units * self.unit) {
            let decoded = &mut self.decoded;
            decoded.clear();
            match &mut self.decoding {
                Decoding::Pcm => decoded.extend(
                    chunk
                        .as_chunks::<SAMPLE>()
                        .0
                        .iter()
                        .map(|bytes| f32::from_le_bytes(*bytes)),
                ),
                Decoding::Dsd {
                    unpacking,
                    converter,
                    dsd,
                } => {
                    dsd.clear();
                    for frame in chunk.chunks_exact(self.unit) {
                        unpacking.unpack(frame, self.channels, dsd);
                    }
                    converter.process(dsd, decoded);
                }
            }
            if !decoded.is_empty() {
                heard(decoded);
            }
        }
    }

    pub fn reset(&mut self) {
        if let Decoding::Dsd { converter, .. } = &mut self.decoding {
            converter.reset();
        }
    }
}
