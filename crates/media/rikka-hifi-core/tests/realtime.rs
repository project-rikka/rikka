use rikka_hifi_core::{Carriage, Follower, Monitor, Plan, SampleFormat};
use rikka_test_alloc::{Usage, measure};

const MOST_UNITS: usize = 512;
const DSD64_WORDS: u32 = 2_822_400 / 32;

fn plans() -> [Plan; 3] {
    [
        Plan {
            rate: 48_000,
            channels: 2,
            format: SampleFormat::S24Packed,
            carriage: Carriage::Pcm,
        },
        Plan {
            rate: 2_822_400 / 16,
            channels: 2,
            format: SampleFormat::S32,
            carriage: Carriage::Dop,
        },
        Plan {
            rate: DSD64_WORDS,
            channels: 2,
            format: SampleFormat::Dsd32Le,
            carriage: Carriage::NativeDsd,
        },
    ]
}

#[test]
fn monitor_path_never_allocates_after_it_is_built() {
    for plan in plans() {
        let monitor = Monitor::new(&plan);
        let channels = usize::from(monitor.channels());
        let mut decoder = monitor.decoder(MOST_UNITS);
        let mut follower = Follower::new(monitor.channels(), monitor.rate(), 4096);
        let units: Vec<u8> = (0..3 * MOST_UNITS * monitor.unit_bytes())
            .map(|at| (at * 37 % 251) as u8)
            .collect();
        let mut out = vec![0.0; 256 * channels];

        let ((), usage) = measure(|| {
            let mut heard = 0;
            for cycle in 0..20 {
                decoder.decode(&units, |decoded| {
                    follower.hear(heard, decoded);
                    heard += (decoded.len() / channels) as u64;
                });
                follower.fill(Some(f64::from(cycle) * 256.0), &mut out);
            }
            decoder.reset();
        });
        assert_eq!(usage, Usage::NONE, "{:?}", plan.carriage);
    }
}
