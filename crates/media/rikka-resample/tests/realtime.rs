use rikka_resample::{ResampleQuality, Resampler};
use rikka_test_alloc::{Usage, measure};

const BLOCKS: [usize; 3] = [64, 256, 5000];
const CALLS: usize = 40;

const CASES: [(ResampleQuality, u32, u32, u16); 6] = [
    (ResampleQuality::Balanced, 48_000, 44_100, 2),
    (ResampleQuality::Balanced, 44_100, 48_000, 2),
    (ResampleQuality::High, 96_000, 48_000, 1),
    (ResampleQuality::Ultra, 22_050, 48_000, 6),
    (ResampleQuality::Fast, 8_000, 44_100, 2),
    (ResampleQuality::Balanced, 48_000, 48_000, 2),
];

#[test]
fn reserved_resampler_never_allocates_and_stays_within_its_bound() {
    for (quality, from, to, channels) in CASES {
        for block in BLOCKS {
            let channels = usize::from(channels);
            let mut resampler = Resampler::with_quality(quality, from, to, channels as u16);
            resampler.reserve(block);
            let most = resampler.max_output_frames(block) * channels;
            let mut output = Vec::with_capacity(most);
            let input: Vec<f32> = (0..block * channels)
                .map(|at| (at as f32 * 0.01).sin())
                .collect();

            let ((), usage) = measure(|| {
                for _ in 0..CALLS {
                    output.clear();
                    resampler.process(&input, &mut output);
                    assert!(
                        output.len() <= most,
                        "{quality:?} {from}->{to} block {block}: {} > {most}",
                        output.len()
                    );
                }
                resampler.reset();
                output.clear();
                resampler.process(&input, &mut output);
            });
            assert_eq!(usage, Usage::NONE, "{quality:?} {from}->{to} block {block}");
        }
    }
}
