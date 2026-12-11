use crate::sample_format::SampleFormat;
use crate::tpdf::Tpdf;

#[derive(Debug, Clone)]
pub struct Quantizer {
    format: SampleFormat,
    bits: u32,
    dither: Option<Tpdf>,
}

impl Quantizer {
    #[must_use]
    pub fn new(format: SampleFormat) -> Quantizer {
        assert!(
            !format.is_dsd(),
            "{format} holds 1-bit DSD, not PCM samples"
        );
        Quantizer {
            format,
            bits: format.precision(),
            dither: None,
        }
    }

    #[must_use]
    pub fn dithered(mut self, dithered: bool) -> Quantizer {
        self.set_dithered(dithered);
        self
    }

    pub fn set_dithered(&mut self, dithered: bool) {
        let needs_dither = dithered && self.format.is_integer();
        if needs_dither != self.dither.is_some() {
            self.dither = needs_dither.then(Tpdf::new);
        }
    }

    #[must_use]
    pub fn is_dithered(&self) -> bool {
        self.dither.is_some()
    }

    #[must_use]
    pub fn bits(&self) -> u32 {
        self.bits
    }

    #[must_use]
    pub fn format(&self) -> SampleFormat {
        self.format
    }

    pub fn write(&mut self, samples: &[f32], out: &mut Vec<u8>) {
        match self.format {
            SampleFormat::F32 => encode(samples, out, f32::to_le_bytes),
            SampleFormat::F64 => encode(samples, out, |sample| f64::from(sample).to_le_bytes()),
            SampleFormat::S16 => self.write_integers::<2>(samples, out),
            SampleFormat::S24Packed => self.write_integers::<3>(samples, out),
            _ => self.write_integers::<4>(samples, out),
        }
    }

    fn write_integers<const BYTES: usize>(&mut self, samples: &[f32], out: &mut Vec<u8>) {
        let scale = f64::from(1_u32 << (self.bits - 1));
        let highest = scale - 1.0;
        match &mut self.dither {
            None => encode(samples, out, |sample| {
                narrowed::<BYTES>(quantized(f64::from(sample) * scale, scale, highest))
            }),
            Some(dither) => encode(samples, out, |sample| {
                let level = f64::from(sample) * scale + dither.next();
                narrowed::<BYTES>(quantized(level, scale, highest))
            }),
        }
    }
}

fn encode<const BYTES: usize>(
    samples: &[f32],
    out: &mut Vec<u8>,
    mut bytes_of: impl FnMut(f32) -> [u8; BYTES],
) {
    let start = out.len();
    out.resize(start + samples.len() * BYTES, 0);
    for (bytes, &sample) in out[start..]
        .as_chunks_mut::<BYTES>()
        .0
        .iter_mut()
        .zip(samples)
    {
        *bytes = bytes_of(sample);
    }
}

fn quantized(level: f64, scale: f64, highest: f64) -> i32 {
    let bounded = level.clamp(-scale, highest);
    let whole = bounded as i64;
    let rest = bounded - whole as f64;
    (whole + i64::from(rest >= 0.5) - i64::from(rest <= -0.5)) as i32
}

fn narrowed<const BYTES: usize>(value: i32) -> [u8; BYTES] {
    let bytes = value.to_le_bytes();
    std::array::from_fn(|index| bytes[index])
}
