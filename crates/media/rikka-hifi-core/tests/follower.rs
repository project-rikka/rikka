use rikka_hifi_core::{Follower, Playhead};

const RATE: u32 = 48_000;
const QUANTUM: f64 = 1024.0;

fn counting(first: u64, frames: u64) -> Vec<f32> {
    (first..first + frames).map(|at| at as f32).collect()
}

#[test]
fn serves_heard_frames_at_their_due_position() {
    let mut follower = Follower::new(1, RATE, RATE as usize);
    follower.hear(0, &counting(0, 4000));
    follower.hear(6000, &counting(6000, 1000));

    let mut out = vec![-1.0; 256];
    follower.fill(Some(1000.0), &mut out);
    assert_eq!(out, counting(1000, 256));

    follower.fill(Some(1256.0), &mut out);
    assert_eq!(out, counting(1256, 256), "follows on without a gap");

    let mut across = vec![-1.0; 5000];
    follower.fill(Some(1512.0), &mut across);
    assert_eq!(&across[..2488], &counting(1512, 2488)[..]);
    assert!(across[2488..4488].iter().all(|sample| *sample == 0.0));
    assert_eq!(&across[4488..], &counting(6000, 512)[..]);
}

#[test]
fn follows_an_output_clock_that_drifts_from_the_graph() {
    for drift in [150e-6, -90e-6] {
        let mut follower = Follower::new(1, RATE, 2 * RATE as usize);
        let mut heard = 0;
        let mut due = 0.0;
        let mut correction = 1.0;
        let mut owed = 0.0;
        let mut expected = None;
        let mut lag = f64::MAX;
        for cycle in 0..(90 * RATE as usize / QUANTUM as usize) {
            while (heard as f64) < due + 0.2 * f64::from(RATE) {
                follower.hear(heard, &counting(heard, 480));
                heard += 480;
            }
            owed += QUANTUM / correction;
            let frames = owed.floor();
            owed -= frames;
            let mut out = vec![0.0; frames as usize];
            correction = follower.fill(Some(due), &mut out);
            if let Some(expected) = expected {
                assert_eq!(out[0], expected, "drift {drift}: resynced at cycle {cycle}");
            }
            expected = Some(out[0] + frames as f32);
            lag = due - f64::from(out[0]);
            due += QUANTUM * (1.0 + drift);
        }
        assert!(lag.abs() < 3.0, "drift {drift}: still {lag} frames off");
        assert!(
            (correction * (1.0 + drift) - 1.0).abs() < 20e-6,
            "drift {drift}: settled on {correction}"
        );
    }
}

#[test]
fn resyncs_when_the_output_jumps_and_rests_while_stopped() {
    let mut follower = Follower::new(2, RATE, RATE as usize);
    let stereo = |first: u64, frames: u64| -> Vec<f32> {
        (first..first + frames)
            .flat_map(|at| [at as f32, -(at as f32)])
            .collect()
    };
    follower.hear(0, &stereo(0, 2048));
    follower.hear(30_000, &stereo(30_000, 2048));

    let mut out = vec![0.0; 2 * 512];
    follower.fill(Some(0.0), &mut out);
    assert_eq!(out, stereo(0, 512));

    assert_eq!(follower.fill(Some(30_000.0), &mut out), 1.0);
    assert_eq!(
        out,
        stereo(30_000, 512),
        "a seek starts from the new position"
    );

    assert_eq!(follower.fill(None, &mut out), 1.0);
    assert!(
        out.iter().all(|sample| *sample == 0.0),
        "a paused output is silent"
    );

    let playhead = Playhead {
        position: 30_512,
        at: 2_000_000_000,
    };
    let due = playhead.heard_at(2_010_000_000, RATE);
    assert_eq!(due, 30_512.0 + 480.0);
    follower.fill(Some(due), &mut out);
    assert_eq!(
        out,
        stereo(30_992, 512),
        "resumes where the output is heard"
    );
}
