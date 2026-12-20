use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use rikka_audio_mix::{
    Buffering, PlayParams, PlaybackEvent, PlaybackWatch, StreamShared, StreamSource, VoiceShared,
    VoiceSource,
};
use rikka_resample::ResampleQuality;

use crate::support::{RATE, Rig};

const CHANNELS: u16 = 2;
const BLOCK_FRAMES: usize = 480;
const LEVEL: i16 = 8192;
const PATIENCE: Duration = Duration::from_secs(10);
const BLOCK_TIME: Duration = Duration::from_millis(10);
const MOST_BLOCKS: usize = 20_000;

struct Playing {
    rig: Rig,
    stream: Arc<StreamShared>,
    events: Receiver<PlaybackEvent>,
    _watch: PlaybackWatch,
}

fn level_wav(frames: u32) -> Vec<u8> {
    let data = frames * u32::from(CHANNELS) * 2;
    let mut wav = Vec::with_capacity(44 + data as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&CHANNELS.to_le_bytes());
    wav.extend_from_slice(&RATE.to_le_bytes());
    wav.extend_from_slice(&(RATE * u32::from(CHANNELS) * 2).to_le_bytes());
    wav.extend_from_slice(&(CHANNELS * 2).to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data.to_le_bytes());
    for _ in 0..frames * u32::from(CHANNELS) {
        wav.extend_from_slice(&LEVEL.to_le_bytes());
    }
    wav
}

fn play(frames: u32, params: PlayParams) -> Playing {
    let decoder = rikka_audio_decode::read(level_wav(frames))
        .decoder()
        .unwrap();
    let voice = Arc::new(VoiceShared::from(&params));
    let (told, events) = mpsc::channel();
    let watch = voice.listeners().add(Arc::new(move |event| {
        let _ = told.send(event);
    }));
    let source = StreamSource::open(
        decoder,
        &params,
        Arc::clone(&voice),
        RATE,
        ResampleQuality::default(),
        Buffering::LOCAL,
    )
    .unwrap();
    let stream = Arc::clone(source.shared());
    let mut rig = Rig::new(CHANNELS, 1.0);
    rig.start(&voice, VoiceSource::Stream(Box::new(source)), RATE);
    Playing {
        rig,
        stream,
        events,
        _watch: watch,
    }
}

impl Playing {
    fn wait_buffered(&mut self) -> usize {
        let mut heard = 0;
        let deadline = Instant::now() + PATIENCE;
        while Instant::now() < deadline {
            match self.events.recv_timeout(BLOCK_TIME) {
                Ok(PlaybackEvent::Buffered) => return heard,
                Ok(_) | Err(RecvTimeoutError::Timeout) => heard += self.render(),
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        panic!("the stream never buffered");
    }

    fn render(&mut self) -> usize {
        let mut out = vec![0.0; BLOCK_FRAMES * usize::from(CHANNELS)];
        self.rig.mixer.render(&mut out);
        out.chunks(usize::from(CHANNELS))
            .filter(|frame| frame.iter().any(|sample| *sample != 0.0))
            .count()
    }

    fn render_until_heard(&mut self) -> usize {
        for _ in 0..MOST_BLOCKS {
            let heard = self.render();
            if heard > 0 {
                return heard;
            }
        }
        panic!("the stream stayed silent");
    }
}

#[test]
fn the_clock_counts_exactly_the_frames_heard() {
    let mut playing = play(RATE * 2, PlayParams::new());
    let mut heard = playing.wait_buffered() + playing.render_until_heard();
    for _ in 0..40 {
        heard += playing.render();
    }

    let reading = playing.stream.reading();
    assert_eq!(reading.base, Duration::ZERO);
    assert_eq!(reading.lap, 0);
    assert_eq!(reading.end as usize, heard);
}

#[test]
fn a_seek_silences_at_once_and_holds_the_clock_at_its_target() {
    let target = Duration::from_secs(1);
    let mut playing = play(RATE * 2, PlayParams::new());
    playing.wait_buffered();
    playing.render_until_heard();
    for _ in 0..10 {
        playing.render();
    }

    playing.stream.request_seek(target.as_secs_f64());
    let held = playing.stream.reading();
    assert_eq!(held.base, target);
    assert_eq!(held.end, 0);
    assert!(!playing.stream.is_buffered());
    assert_eq!(playing.render(), 0, "stale sound played after the seek");

    let heard = playing.wait_buffered() + playing.render_until_heard();
    assert!(playing.stream.is_buffered());
    let reading = playing.stream.reading();
    assert_eq!(reading.base, target);
    assert_eq!(reading.end as usize, heard);
}

#[test]
fn a_looping_stream_counts_laps_without_losing_frames() {
    let frames = RATE / 5;
    let mut playing = play(frames, PlayParams::new().looping(true));
    let mut heard = playing.wait_buffered() + playing.render_until_heard();
    for _ in 0..MOST_BLOCKS {
        heard += playing.render();
        if heard > frames as usize * 3 {
            break;
        }
    }

    let reading = playing.stream.reading();
    assert!(reading.lap >= 3, "only {} laps were counted", reading.lap);
    assert_eq!(
        reading.lap as usize * frames as usize + reading.end as usize,
        heard
    );
}
