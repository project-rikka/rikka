use std::time::Duration;

use rikka_playout::SpeechType;

use crate::support::{Network, count_glitches, silent_tail, simulate, speech_span};

const PACKETS: u32 = 500;

#[test]
fn steady_stream_plays_without_gaps() {
    let run = simulate(Network::steady(), PACKETS, silent_tail(PACKETS), 11.0);

    let span = speech_span(&run.speech);
    assert!(
        span.iter().all(|kind| *kind == SpeechType::Speech),
        "a steady stream was concealed"
    );
    assert_eq!(count_glitches(&run.output), 0);
    let steady = run.targets[run.targets.len() / 2];
    assert!(
        steady <= Duration::from_millis(40),
        "a clean network buffers {steady:?}"
    );
}

#[test]
fn lost_packet_recovered_from_fec() {
    let network = Network {
        delay: Box::new(|_| Duration::from_millis(40)),
        lost: Box::new(|index| index == 100 || index == 300),
        sender_speed: 1.0,
    };

    let run = simulate(network, PACKETS, silent_tail(PACKETS), 11.0);

    assert_eq!(run.counts.recovered.get(), 2);
    assert_eq!(run.counts.concealed.get(), 0);
    assert_eq!(count_glitches(&run.output), 0);
}

#[test]
fn cut_stream_conceals_then_goes_silent() {
    let run = simulate(Network::steady(), 200, None, 6.0);

    assert!((1..=12).contains(&run.counts.concealed.get()));
    assert!(
        run.speech
            .iter()
            .rev()
            .take(100)
            .all(|kind| *kind == SpeechType::Silence)
    );
}

#[test]
fn burst_after_stall_returns_to_low_latency() {
    let network = Network {
        delay: Box::new(|index| {
            if (100..110).contains(&index) {
                Duration::from_millis(40 + u64::from(110 - index) * 20)
            } else {
                Duration::from_millis(40)
            }
        }),
        lost: Box::new(|_| false),
        sender_speed: 1.0,
    };

    let run = simulate(network, PACKETS, silent_tail(PACKETS), 11.0);

    assert_eq!(run.counts.recovered.get(), 0);
    assert_eq!(
        run.counts.decoded.get(),
        PACKETS,
        "the stalled packets were dropped"
    );
    assert!(
        run.counts.concealed.get() <= 12,
        "the stall is concealed for too long"
    );
    assert_eq!(count_glitches(&run.output), 0);
    let late = run.buffered[run.buffered.len() - 200];
    assert!(
        late <= Duration::from_millis(100),
        "the burst still sits in the buffer: {late:?}"
    );
}
