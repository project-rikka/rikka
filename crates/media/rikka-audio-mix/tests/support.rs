use std::sync::Arc;

use rikka_audio_decode::Sound;
use rikka_audio_mix::{Mixer, Param, Retired, Silence, Voice, VoiceShared, VoiceSource};

pub(crate) const RATE: u32 = 48_000;

pub(crate) struct Rig {
    pub(crate) mixer: Mixer,
    pub(crate) retired: rikka_ring::Consumer<Retired>,
    pub(crate) silence: Silence,
    commands: rikka_ring::Producer<Box<Voice>>,
    started: u64,
}

impl Rig {
    pub(crate) fn new(channels: u16, master_volume: f32) -> Rig {
        let (commands, pending) = rikka_ring::channel(1024);
        let (finished, retired) = rikka_ring::channel(4096);
        let silence = Silence::default();
        let mixer = Mixer::new(
            RATE,
            channels,
            pending,
            finished,
            Param::new(master_volume),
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

    pub(crate) fn start(&mut self, shared: &Arc<VoiceShared>, source: VoiceSource, rate: u32) {
        let voice = Voice::new(Arc::clone(shared), source, rate, self.started);
        self.started += 1;
        assert!(self.commands.push(Box::new(voice)).is_ok(), "queue full");
    }
}

pub(crate) fn sound(frames: usize, channels: u16, rate: u32) -> Sound {
    let samples = (0..frames * usize::from(channels))
        .map(|at| (at as f32 * 0.013).sin() * 0.5)
        .collect();
    Sound::from_samples(samples, channels, rate)
}
