use rikka_hifi_core::{
    Carriage, Codec, DsdToPcm, Framing, Monitor, Pipeline, Plan, SampleFormat, SourceFormat,
    amplitude, dsd_word_rate,
};

const DSD64: u32 = 2_822_400;

fn pcm_plan(rate: u32, format: SampleFormat) -> Plan {
    Plan {
        rate,
        channels: 2,
        format,
        carriage: Carriage::Pcm,
    }
}

fn ramp(frames: usize) -> Vec<f32> {
    (0..frames * 2)
        .map(|at| ((at * 7919) % 2001) as f32 / 1000.0 - 1.0)
        .collect()
}

fn noise(bytes: usize) -> Vec<u8> {
    let mut state = 0x2545_F491_u32;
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
fn monitored_frames_keep_the_output_and_carry_the_signal_before_volume() {
    let source = SourceFormat::pcm(44_100, 2).bits(16).codec(Codec::Flac);
    let cases = [
        (SampleFormat::S16, 0.0, 1.0),
        (SampleFormat::S24Packed, -3.0, 0.5),
        (SampleFormat::S32, 2.0, 0.0),
    ];
    for (format, replay_gain, volume) in cases {
        let plan = pcm_plan(44_100, format);
        let samples = ramp(4096);
        let mut plain = Pipeline::new(&source, plan, Framing::Plain);
        let mut monitored = Pipeline::new(&source, plan, Framing::Monitored);
        let mut expected = Vec::new();
        let mut framed = Vec::new();
        for (pipeline, out) in [(&mut plain, &mut expected), (&mut monitored, &mut framed)] {
            pipeline.set_replay_gain(replay_gain);
            pipeline.set_volume(Some(volume));
            pipeline.pcm(&samples, out);
            pipeline.finish(out);
        }

        let frame = Framing::Monitored.frame_bytes(&plan);
        let output_frame = plan.frame_bytes();
        let mut output = Vec::new();
        let mut heard = Vec::new();
        for ring_frame in framed.chunks_exact(frame) {
            output.extend_from_slice(&ring_frame[..output_frame]);
            heard.extend(
                ring_frame[output_frame..]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|bytes| f32::from_le_bytes(*bytes)),
            );
        }
        assert_eq!(framed.len() % frame, 0, "{format}");
        assert_eq!(output, expected, "output bytes in {format}");
        let gain = amplitude(replay_gain);
        let unattenuated: Vec<f32> = samples.iter().map(|sample| sample * gain).collect();
        assert_eq!(heard, unattenuated, "monitor signal in {format}");
    }
}

#[test]
fn dsd_monitor_decodes_exactly_what_the_output_carries() {
    let cases = [
        (Carriage::Dop, SampleFormat::S32),
        (Carriage::Dop, SampleFormat::S24),
        (Carriage::Dop, SampleFormat::S24Packed),
        (Carriage::NativeDsd, SampleFormat::Dsd8),
        (Carriage::NativeDsd, SampleFormat::Dsd16Le),
        (Carriage::NativeDsd, SampleFormat::Dsd16Be),
        (Carriage::NativeDsd, SampleFormat::Dsd32Le),
        (Carriage::NativeDsd, SampleFormat::Dsd32Be),
    ];
    let dsd = noise(2 * 32 * 256);
    let mut reference = Vec::new();
    DsdToPcm::new(DSD64, 2).process(&dsd, &mut reference);
    for (carriage, format) in cases {
        let rate = match carriage {
            Carriage::Dop => DSD64 / 16,
            _ => dsd_word_rate(DSD64, format),
        };
        let plan = Plan {
            rate,
            channels: 2,
            format,
            carriage,
        };
        let mut pipeline = Pipeline::new(&SourceFormat::dsd(DSD64, 2), plan, Framing::Monitored);
        let mut carried = Vec::new();
        pipeline.dsd(&dsd, &mut carried);

        let monitor = Monitor::new(&plan);
        assert_eq!(Framing::Monitored.frame_bytes(&plan), plan.frame_bytes());
        assert_eq!(monitor.rate(), DsdToPcm::pcm_rate(DSD64), "{format}");
        let mut decoder = monitor.decoder(2);
        let mut decoded = Vec::new();
        for units in carried.chunks(monitor.unit_bytes() * 3) {
            decoder.decode(units, |samples| decoded.extend_from_slice(samples));
        }
        assert_eq!(decoded, reference, "{carriage:?} in {format}");
        let output_frames = carried.len() / plan.frame_bytes();
        let monitor_frames = decoded.len() / 2;
        assert_eq!(
            output_frames,
            monitor_frames * monitor.output_frames_per_frame() as usize,
            "{format}"
        );
    }
}
