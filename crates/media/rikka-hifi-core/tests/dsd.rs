use std::f64::consts::PI;

use rikka_hifi_core::{DSD_SILENCE, DopPacker, DsdPacker, DsdToPcm, SampleFormat};

const TAPS_PER_DECIMATION: usize = 24;
const FILTER_TOLERANCE: f32 = 1e-5;

fn windowed_sinc(taps: usize, cutoff: f64) -> Vec<f64> {
    let middle = (taps - 1) as f64 / 2.0;
    let filter: Vec<f64> = (0..taps)
        .map(|n| {
            let offset = n as f64 - middle;
            let ideal = match offset == 0.0 {
                true => 2.0 * cutoff,
                false => (2.0 * PI * cutoff * offset).sin() / (PI * offset),
            };
            let position = n as f64 / (taps - 1) as f64;
            ideal * (0.42 - 0.5 * (2.0 * PI * position).cos() + 0.08 * (4.0 * PI * position).cos())
        })
        .collect();
    let total: f64 = filter.iter().sum();
    filter.iter().map(|tap| tap / total).collect()
}

fn direct_form(dsd_rate: u32, channels: usize, dsd: &[u8]) -> Vec<f32> {
    let decimation = (dsd_rate / DsdToPcm::pcm_rate(dsd_rate)) as usize;
    let filter = windowed_sinc(decimation * TAPS_PER_DECIMATION, 0.25 / decimation as f64);
    let depth = filter.len() / 8;
    let steps = dsd.len() / channels;
    let byte = |channel: usize, step: isize| match step {
        step if step < 0 => DSD_SILENCE,
        step => dsd[step as usize * channels + channel],
    };
    let mut out = Vec::new();
    for step in (decimation / 8 - 1..steps).step_by(decimation / 8) {
        for channel in 0..channels {
            let sum: f64 = (0..depth)
                .flat_map(|age| (0..8).map(move |bit| (age, bit)))
                .map(|(age, bit)| {
                    let level = match (byte(channel, step as isize - age as isize) >> bit) & 1 {
                        1 => 1.0,
                        _ => -1.0,
                    };
                    filter[age * 8 + bit] * level
                })
                .sum();
            out.push(sum as f32);
        }
    }
    out
}

fn noise(bytes: usize) -> Vec<u8> {
    let mut state = 0x9E37_79B9_u32;
    (0..bytes)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state.to_le_bytes()[0]
        })
        .collect()
}

#[test]
fn dop_frames_alternate_markers() {
    let dsd = [0x11, 0x21, 0x12, 0x22, 0x13, 0x23, 0x14, 0x24];
    let cases: [(SampleFormat, Vec<u8>); 3] = [
        (
            SampleFormat::S32,
            vec![
                0, 0x12, 0x11, 0x05, 0, 0x22, 0x21, 0x05, 0, 0x14, 0x13, 0xFA, 0, 0x24, 0x23, 0xFA,
            ],
        ),
        (
            SampleFormat::S24,
            vec![
                0x12, 0x11, 0x05, 0, 0x22, 0x21, 0x05, 0, 0x14, 0x13, 0xFA, 0, 0x24, 0x23, 0xFA, 0,
            ],
        ),
        (
            SampleFormat::S24Packed,
            vec![
                0x12, 0x11, 0x05, 0x22, 0x21, 0x05, 0x14, 0x13, 0xFA, 0x24, 0x23, 0xFA,
            ],
        ),
    ];
    for (format, expected) in cases {
        let mut packed = Vec::new();
        DopPacker::new(2, format).pack(&dsd, &mut packed);
        assert_eq!(packed, expected, "DoP in {format}");
    }
}

#[test]
fn dop_splits_input_and_pads_tail() {
    let mut whole = Vec::new();
    DopPacker::new(2, SampleFormat::S24Packed).pack(&[1, 2, 3, 4, 5, 6], &mut whole);

    let mut split = Vec::new();
    let mut packer = DopPacker::new(2, SampleFormat::S24Packed);
    packer.pack(&[1], &mut split);
    packer.pack(&[2, 3, 4, 5], &mut split);
    packer.pack(&[6], &mut split);
    packer.finish(&mut split);

    assert_eq!(&split[..6], &whole[..]);
    assert_eq!(&split[6..], &[DSD_SILENCE, 5, 0xFA, DSD_SILENCE, 6, 0xFA]);
}

#[test]
fn native_dsd_words_are_oldest_byte_first() {
    let dsd = [0xA0, 0xB0, 0xA1, 0xB1, 0xA2, 0xB2, 0xA3, 0xB3];
    let cases: [(SampleFormat, Vec<u8>); 4] = [
        (SampleFormat::Dsd8, dsd.to_vec()),
        (
            SampleFormat::Dsd16Be,
            vec![0xA0, 0xA1, 0xB0, 0xB1, 0xA2, 0xA3, 0xB2, 0xB3],
        ),
        (
            SampleFormat::Dsd32Be,
            vec![0xA0, 0xA1, 0xA2, 0xA3, 0xB0, 0xB1, 0xB2, 0xB3],
        ),
        (
            SampleFormat::Dsd32Le,
            vec![0xA3, 0xA2, 0xA1, 0xA0, 0xB3, 0xB2, 0xB1, 0xB0],
        ),
    ];
    for (format, expected) in cases {
        let mut packed = Vec::new();
        DsdPacker::new(2, format).pack(&dsd, &mut packed);
        assert_eq!(packed, expected, "{format}");
    }
}

#[test]
fn dsd_to_pcm_keeps_level() {
    let mut converter = DsdToPcm::new(2_822_400, 1);
    assert_eq!(converter.rate(), 88_200);

    let mut silence = Vec::new();
    converter.process(&vec![DSD_SILENCE; 8192], &mut silence);
    assert_eq!(silence.len(), 8192 / 4);
    assert!(silence.iter().all(|sample| sample.abs() < 1e-3));

    let mut high = Vec::new();
    converter.process(&vec![0xFF; 8192], &mut high);
    let settled = &high[high.len() / 2..];
    assert!(settled.iter().all(|sample| (sample - 1.0).abs() < 1e-3));
}

#[test]
fn dsd_to_pcm_follows_the_direct_form_filter() {
    for (dsd_rate, channels) in [(2_822_400, 2), (11_289_600, 1), (22_579_200, 3)] {
        let dsd = noise(channels * 4096);
        let expected = direct_form(dsd_rate, channels, &dsd);
        let mut converter = DsdToPcm::new(dsd_rate, channels as u16);
        let mut converted = Vec::new();
        for chunk in dsd.chunks(channels * 37) {
            converter.process(chunk, &mut converted);
        }
        assert_eq!(converted.len(), expected.len(), "{dsd_rate} Hz");
        for (index, (got, want)) in converted.iter().zip(&expected).enumerate() {
            assert!(
                (got - want).abs() < FILTER_TOLERANCE,
                "{dsd_rate} Hz sample {index}: {got} against {want}"
            );
        }

        converter.reset();
        let mut again = Vec::new();
        converter.process(&dsd, &mut again);
        assert_eq!(again, converted, "{dsd_rate} Hz after reset");
    }
}
