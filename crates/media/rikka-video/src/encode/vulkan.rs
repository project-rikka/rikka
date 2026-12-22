use std::collections::VecDeque;
use std::time::Duration;

use rikka_ffmpeg::avutil::AVRational;
use rikka_gpu::{DmabufSpec, Gpu, VideoFormat};
use rikka_vulkan_video::{
    Codec, Encoded, Encoder, Error as VulkanError, Imported, Pending, Rate, Request,
};

use crate::coded::{MUXED, StreamInfo};
use crate::encode::config::{Delivery, Latency, ParameterSets, RateControl, Spec, VideoCodec};
use crate::encode::quality;
use crate::error::{Error, Result};
use rikka_coded::Coded;

const SINGLE_REFERENCE: u8 = 1;
const DEFAULT_BITS_PER_PIXEL: f64 = 0.1;
const QUALITY_BITS_PER_PIXEL: f64 = 0.3;
const IMMEDIATE_BUFFER: Duration = Duration::from_millis(500);
const BUFFERED_BUFFER: Duration = Duration::from_secs(1);
const PIPELINED_PICTURES: u8 = 2;

pub(crate) struct VulkanCoder {
    encoder: Encoder,
    spec: Spec,
    last_frame: Option<u32>,
    in_flight: VecDeque<(Pending, Duration)>,
}

impl VulkanCoder {
    pub(crate) fn supports(gpu: &Gpu, codec: VideoCodec) -> bool {
        vulkan_codec(codec)
            .is_some_and(|codec| Encoder::supports(gpu, codec, VideoFormat::default()))
    }

    pub(crate) fn open(spec: &Spec, gpu: Option<&Gpu>) -> Result<VulkanCoder> {
        let gpu = gpu.ok_or_else(|| {
            Error::Unsupported("Vulkan Video needs a device on the dmabufs' GPU".into())
        })?;
        let codec = vulkan_codec(spec.codec).ok_or_else(|| {
            Error::Unsupported(format!("Vulkan Video does not encode {:?}", spec.codec))
        })?;
        let encoder = Encoder::builder(gpu, codec, spec.width, spec.height)
            .frame_rate(spec.nominal_rate())
            .references(SINGLE_REFERENCE)
            .in_flight(match spec.delivery {
                Delivery::Immediate => 1,
                Delivery::Pipelined => PIPELINED_PICTURES,
            })
            .rate(rate(spec))
            .build()?;
        Ok(VulkanCoder {
            encoder,
            spec: *spec,
            last_frame: None,
            in_flight: VecDeque::new(),
        })
    }

    pub(crate) fn name(&self) -> &str {
        self.encoder.name()
    }

    pub(crate) fn import(&self, spec: &DmabufSpec<'_>) -> Result<Imported> {
        Ok(self.encoder.import(spec)?)
    }

    pub(crate) fn stream(&self) -> Result<StreamInfo> {
        let (numerator, denominator) = self.spec.frame_rate;
        StreamInfo::from_parameter_sets(
            self.spec.codec,
            self.encoder.size(),
            self.encoder.parameter_sets(),
            MUXED,
            AVRational {
                num: numerator as i32,
                den: denominator as i32,
            },
        )
    }

    pub(crate) fn set_bitrate(&mut self, bitrate: u64) {
        self.spec.rate = RateControl::Bitrate(bitrate);
        self.encoder.set_rate(rate(&self.spec));
    }

    pub(crate) fn encode(
        &mut self,
        source: &Imported,
        at: Duration,
        keyframe: bool,
        coded: &mut Vec<Coded>,
    ) -> Result<()> {
        let request = match (keyframe, self.last_frame) {
            (false, Some(last)) => Request::predicted(last),
            _ => Request::intra(),
        };
        let request = match self.spec.rate {
            RateControl::Quality(level) => request.constant(quality::coded_qp(level)),
            RateControl::Default | RateControl::Bitrate(_) => request,
        };
        if self.spec.delivery == Delivery::Immediate {
            let encoded = match self.encoder.encode(source, request) {
                Err(VulkanError::Evicted(frame)) => {
                    tracing::debug!(frame, "the reference left the ring; coding an intra frame");
                    self.encoder.encode(source, Request::intra())?
                }
                encoded => encoded?,
            };
            self.last_frame = Some(encoded.frame);
            coded.push(self.packet(encoded, at));
            return Ok(());
        }
        let pending = match self.encoder.submit(source, request) {
            Err(VulkanError::Evicted(frame)) => {
                tracing::debug!(frame, "the reference left the ring; coding an intra frame");
                self.encoder.submit(source, Request::intra())?
            }
            pending => pending?,
        };
        self.last_frame = Some(pending.frame());
        self.in_flight.push_back((pending, at));
        while self.in_flight.len() >= usize::from(PIPELINED_PICTURES) {
            self.collect(coded)?;
        }
        Ok(())
    }

    pub(crate) fn finish(&mut self, coded: &mut Vec<Coded>) -> Result<()> {
        while !self.in_flight.is_empty() {
            self.collect(coded)?;
        }
        Ok(())
    }

    fn collect(&mut self, coded: &mut Vec<Coded>) -> Result<()> {
        if let Some((pending, at)) = self.in_flight.pop_front() {
            let encoded = self.encoder.collect(pending)?;
            coded.push(self.packet(encoded, at));
        }
        Ok(())
    }

    fn packet(&self, encoded: Encoded, at: Duration) -> Coded {
        let data = match (self.spec.parameter_sets, encoded.intra) {
            (ParameterSets::OutOfBand, true) => encoded
                .data
                .strip_prefix(self.encoder.parameter_sets())
                .map_or_else(|| encoded.data.clone(), <[u8]>::to_vec),
            _ => encoded.data,
        };
        let pts_us = at.as_micros().min(i64::MAX as u128) as i64;
        Coded {
            data: data.into(),
            pts_us,
            dts_us: pts_us,
            duration_us: self.spec.frame_interval().as_micros() as i64,
            keyframe: encoded.intra,
        }
    }
}

impl std::fmt::Debug for VulkanCoder {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("VulkanCoder")
            .field("encoder", &self.encoder)
            .finish_non_exhaustive()
    }
}

fn vulkan_codec(codec: VideoCodec) -> Option<Codec> {
    match codec {
        VideoCodec::H264 => Some(Codec::H264),
        VideoCodec::Hevc => Some(Codec::H265),
        VideoCodec::Av1 | VideoCodec::Vp9 => None,
    }
}

fn rate(spec: &Spec) -> Rate {
    let pixel_rate = f64::from(spec.width) * f64::from(spec.height) * f64::from(spec.frame_rate.0)
        / f64::from(spec.frame_rate.1);
    let bitrate = match spec.rate {
        RateControl::Bitrate(bitrate) => bitrate,
        RateControl::Default => (pixel_rate * DEFAULT_BITS_PER_PIXEL) as u64,
        RateControl::Quality(level) => {
            (pixel_rate * QUALITY_BITS_PER_PIXEL * f64::from(level) / 100.0) as u64
        }
    };
    let buffer = match spec.latency {
        Latency::Immediate => IMMEDIATE_BUFFER,
        Latency::Buffered => BUFFERED_BUFFER,
    };
    Rate {
        bitrate: bitrate.max(1),
        buffer,
        ..Rate::default()
    }
}
