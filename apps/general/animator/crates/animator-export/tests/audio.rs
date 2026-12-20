use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;

use animator_cast::Resolution;
use animator_export::{
    Encoding, Export, Job, MIX_RATE, Plan, Report, Reporter, Request, Soundtrack, Target,
};
use animator_sound::{Arrangement, SoundClip};
use animator_transport::{MediaCache, probe};
use rikka_audio_decode::{WavDepth, WavWriter};

const LONGEST_EXPORT: Duration = Duration::from_secs(30);
const MEDIA_BUDGET: usize = 64 * 1024 * 1024;

fn write_tone(path: &Path) {
    let mut writer = WavWriter::create(path, MIX_RATE, 2, WavDepth::Float32).expect("a WAV file");
    let frames = MIX_RATE as usize;
    let samples: Vec<f32> = (0..frames).flat_map(|_| [0.5, -0.25]).collect();
    writer.write(&samples).expect("written samples");
    writer.finish().expect("a finished WAV file");
}

#[test]
fn sound_only_export_writes_the_mix() {
    let folder = tempfile::tempdir().expect("a folder");
    let tone = folder.path().join("tone.wav");
    write_tone(&tone);
    let length = probe(&tone).expect("a probe").length;
    let mut arrangement = Arrangement::default();
    let track = arrangement.add_track("Music");
    arrangement
        .place_clip(track, SoundClip::new(&tone, length).with_start(0.5))
        .expect("the clip fits");
    let export = Export {
        resolution: Resolution::default(),
        encoding: Encoding {
            target: Target::Audio,
            sound_format: rikka_video::SoundFormat::Wav,
            wav_depth: WavDepth::Float32,
            ..Encoding::default()
        },
        first: 0,
        last: 59,
        sphere: None,
    };
    let path = folder.path().join("mix.wav");
    let (sender, reports) = mpsc::channel();
    let reporter: Reporter = Arc::new(move |report: Report| {
        let _ = sender.send(report);
    });
    let mut job = Job::start(
        Request {
            export,
            sound: Some(Soundtrack {
                arrangement: Arc::new(arrangement),
                media: MediaCache::new(MEDIA_BUDGET).expect("a cache"),
            }),
            path: path.clone(),
        },
        reporter,
    )
    .expect("a job");
    assert!(!job.awaits_stage());
    let summary = loop {
        match reports.recv_timeout(LONGEST_EXPORT).expect("a report") {
            Report::Finished(summary) => break summary,
            Report::Failed(error) => panic!("export failed: {error}"),
            report => job.apply_report(report),
        }
    };
    assert_eq!(summary.path, path);
    assert_eq!(summary.undecodable, 0);
    let written = rikka_audio_decode::read(path.as_path())
        .decode()
        .expect("a mix");
    let plan = Plan::new(0, 59, export.encoding.frame_rate);
    let expected = plan.samples(plan.frames() - 1, MIX_RATE).end;
    assert_eq!(written.frames(), expected);
    assert_eq!(written.channels(), 2);
    let samples = written.samples();
    let frame = |time: f64| {
        let at = (time * f64::from(MIX_RATE)) as usize;
        (samples[2 * at], samples[2 * at + 1])
    };
    assert_eq!(frame(0.25), (0.0, 0.0));
    assert_eq!(frame(1.0), (0.5, -0.25));
    assert_eq!(frame(1.9), (0.0, 0.0));
}
