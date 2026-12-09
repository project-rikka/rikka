use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use rikka_audio_decode::Sound;
use rikka_audio_mix::{
    BufferedSource, Mixer, Param, PlayParams, PlaybackEvent, Retired, Silence, StreamShared,
    StreamSource, Voice, VoiceShared, VoiceSource,
};
use rikka_test_alloc::{Usage, measure};

const RATE: u32 = 48_000;
const CHANNELS: u16 = 2;
const QUANTUM: usize = 512 * CHANNELS as usize;
const BUFFERED: usize = 70;
const FED_RING: usize = 4096;

struct Rig {
    mixer: Mixer,
    commands: rikka_ring::Producer<Box<Voice>>,
    retired: rikka_ring::Consumer<Retired>,
    silence: Silence,
    started: u64,
}

impl Rig {
    fn new() -> Rig {
        let (commands, pending) = rikka_ring::channel(1024);
        let (finished, retired) = rikka_ring::channel(4096);
        let silence = Silence::default();
        let mixer = Mixer::new(
            RATE,
            CHANNELS,
            pending,
            finished,
            Param::new(0.8),
            silence.clone(),
        );
        Rig {
            mixer,
            commands,
            retired,
            silence,
            started: 0,
        }
    }

    fn start(&mut self, shared: &Arc<VoiceShared>, source: VoiceSource, rate: u32) {
        let voice = Voice::new(Arc::clone(shared), source, rate, self.started);
        self.started += 1;
        assert!(self.commands.push(Box::new(voice)).is_ok(), "queue full");
    }
}

fn sound(frames: usize, channels: u16, rate: u32) -> Sound {
    let samples = (0..frames * usize::from(channels))
        .map(|at| (at as f32 * 0.013).sin() * 0.5)
        .collect();
    Sound::from_samples(samples, channels, rate)
}

#[test]
fn rendering_never_touches_the_heap_and_retires_finished_voices() {
    let mut rig = Rig::new();
    let finished = Arc::new(AtomicUsize::new(0));
    let mut watches = Vec::new();
    let mut buffered = Vec::new();
    for index in 0..BUFFERED {
        let channels = [1, 2, 6][index % 3];
        let rate = [RATE, 44_100, 22_050][index % 3];
        let params = PlayParams::new()
            .volume(0.5)
            .pan(index as f32 / BUFFERED as f32 * 2.0 - 1.0)
            .looping(index % 7 == 0)
            .start_at(Duration::from_millis(index as u64 % 5));
        let shared = Arc::new(VoiceShared::from(&params));
        let counter = Arc::clone(&finished);
        watches.push(shared.listeners().add(Arc::new(move |event| {
            if event == PlaybackEvent::Finished {
                counter.fetch_add(1, Ordering::Relaxed);
            }
        })));
        let source = BufferedSource::new(sound(2000 + index * 37, channels, rate), &params);
        rig.start(&shared, VoiceSource::Buffered(source), rate);
        buffered.push(shared);
    }

    let fed_shared = Arc::new(StreamShared::new(RATE, None).unwrap());
    let (mut feed, fed_ring) = rikka_ring::channel::<f32>(FED_RING);
    let fed_voice = Arc::new(VoiceShared::from(&PlayParams::new()));
    let fed = StreamSource::fed(fed_ring, Arc::clone(&fed_shared), usize::from(CHANNELS));
    rig.start(&fed_voice, VoiceSource::Stream(Box::new(fed)), RATE);
    let fed_samples = sound(FED_RING / 2, CHANNELS, RATE);

    let mut out = vec![0.0; QUANTUM];
    let ((), usage) = measure(|| {
        for cycle in 0..400 {
            if cycle % 3 == 0 {
                feed.push_slice(fed_samples.samples());
            }
            match cycle {
                20 => buffered[1].set_volume(0.1),
                30 => buffered[2].seek_to(Duration::from_millis(1), RATE),
                40 => buffered[3].set_paused(true),
                60 => buffered[3].set_paused(false),
                80 => fed_shared.request_flush(),
                120 => buffered.iter().for_each(|voice| voice.stop()),
                200 => fed_voice.stop(),
                _ => {}
            }
            rig.mixer.render(&mut out);
        }
    });
    assert_eq!(usage, Usage::NONE, "the render path used the heap");
    assert!(rig.silence.is_silent(), "every voice has ended");

    let mut retired = 0;
    while let Some(voice) = rig.retired.pop() {
        drop(voice);
        retired += 1;
    }
    assert_eq!(retired, BUFFERED + 1, "every voice left the render thread");
    assert_eq!(
        finished.load(Ordering::Relaxed),
        BUFFERED,
        "voices report Finished once their owner drops them"
    );
    drop(watches);
}
