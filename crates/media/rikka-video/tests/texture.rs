use std::path::Path;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use rikka_gpu::TextureFormat;
use rikka_renderer::{Node, Scene};
use rikka_test_renderer::TestRenderer;
use rikka_types::{PixelSize, Rect};
use rikka_video::{FrameState, Pace, TextureFrame, VideoTexture};

use crate::support::{FPS, HEIGHT, WIDTH, recording, shade};

const PATIENCE: Duration = Duration::from_secs(30);

fn headless_renderer() -> Option<TestRenderer> {
    rikka_test_renderer::renderer("rikka-video-texture-test")
        .inspect_err(|error| eprintln!("skipping: no usable GPU ({error})"))
        .ok()
}

fn at(index: u32) -> Duration {
    Duration::from_millis(u64::from(index) * 1000 / u64::from(FPS))
}

struct Showing {
    video: VideoTexture,
    ready: Receiver<()>,
}

impl Showing {
    fn open(renderer: &TestRenderer, path: &Path) -> Self {
        let video = VideoTexture::open(path, renderer.uploads(), TextureFormat::Rgba8Premultiplied);
        let (wake, ready) = channel();
        video.on_ready(move || {
            let _ = wake.send(());
        });
        Self { video, ready }
    }

    fn settled(&mut self, time: Duration, pace: Pace) -> FrameState<TextureFrame> {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let shown = self.video.show(time, pace);
            if shown.is_final() {
                return shown;
            }
            let left = deadline
                .checked_duration_since(Instant::now())
                .unwrap_or_else(|| panic!("no exact frame for {time:?} in time"));
            let _ = self.ready.recv_timeout(left);
        }
    }

    fn exact(&mut self, time: Duration, pace: Pace) -> TextureFrame {
        match self.settled(time, pace) {
            FrameState::Exact(frame) => frame,
            other => panic!(
                "the video failed at {time:?}: {other:?} ({:?})",
                self.video.failure()
            ),
        }
    }
}

fn middle_level(renderer: &mut TestRenderer, frame: TextureFrame) -> u8 {
    let (width, height) = (frame.size.width, frame.size.height);
    let mut scene = Scene::new();
    scene.insert(Node::image(
        Rect::new(0.0, 0.0, width as f32, height as f32),
        frame.texture,
    ));
    scene.notify_texture_updated(frame.texture);
    let mut target = renderer.create_target(width, height).expect("a target");
    renderer.draw(&mut scene, &mut target).expect("drawn");
    let pixels = renderer.read_pixels(&mut target).expect("read back");
    pixels[((height / 2 * width + width / 2) * 4) as usize]
}

fn assert_shows(renderer: &mut TestRenderer, frame: TextureFrame, index: u32) {
    assert_eq!(
        frame.pts,
        at(index),
        "the frame shown starts at frame {index}"
    );
    let level = middle_level(renderer, frame);
    assert!(
        level.abs_diff(shade(index)) <= 2,
        "the texture holds frame {index} (level {}), not level {level}",
        shade(index)
    );
}

#[test]
fn shows_the_exact_frame_at_any_time() {
    let Some(mut renderer) = headless_renderer() else {
        return;
    };
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("shades.mp4");
    if !recording(&path, false) {
        return;
    }
    let mut showing = Showing::open(&renderer, &path);

    let mut texture = None;
    for index in [12, 13, 40, 3, 0, 59, 25] {
        let time = at(index) + Duration::from_millis(30);
        let frame = showing.exact(time, Pace::Still);
        assert_eq!(frame.size, PixelSize::new(WIDTH, HEIGHT));
        assert_shows(&mut renderer, frame, index);
        assert!(
            texture.is_none_or(|texture| texture == frame.texture),
            "frames of one size reuse one texture"
        );
        texture = Some(frame.texture);
    }

    let info = showing.video.info().expect("probed");
    assert_eq!((info.width, info.height), (WIDTH, HEIGHT));
    assert!(!info.has_audio);
}

#[test]
fn a_jump_shows_the_last_frame_until_the_wanted_one_lands() {
    let Some(mut renderer) = headless_renderer() else {
        return;
    };
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("shades.mkv");
    if !recording(&path, false) {
        return;
    }
    let mut showing = Showing::open(&renderer, &path);
    let early = showing.exact(at(5), Pace::Still);
    assert_shows(&mut renderer, early, 5);

    match showing.video.show(at(50), Pace::Still) {
        FrameState::Near(frame) => assert_eq!(frame.pts, at(5), "the last frame stands in"),
        FrameState::Exact(frame) => assert_shows(&mut renderer, frame, 50),
        other => panic!("a jump lost the picture: {other:?}"),
    }
    let late = showing.exact(at(50), Pace::Still);
    assert_shows(&mut renderer, late, 50);
}

#[test]
fn playing_reads_ahead_in_order() {
    let Some(mut renderer) = headless_renderer() else {
        return;
    };
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("shades.mp4");
    if !recording(&path, false) {
        return;
    }
    let mut showing = Showing::open(&renderer, &path);
    for index in 20..30 {
        let frame = showing.exact(at(index), Pace::Playing);
        assert_shows(&mut renderer, frame, index);
    }
}

#[test]
fn fitting_bounds_the_texture() {
    let Some(renderer) = headless_renderer() else {
        return;
    };
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("shades.mp4");
    if !recording(&path, true) {
        return;
    }
    let mut showing = Showing::open(&renderer, &path);
    showing
        .video
        .fit(Some(PixelSize::new(WIDTH / 2, HEIGHT / 2)));
    let frame = showing.exact(at(10), Pace::Still);
    assert_eq!(frame.size, PixelSize::new(WIDTH / 2, HEIGHT / 2));
    assert!(showing.video.info().expect("probed").has_audio);
}

#[test]
fn a_missing_file_goes_offline() {
    let Some(renderer) = headless_renderer() else {
        return;
    };
    let directory = tempfile::tempdir().unwrap();
    let mut showing = Showing::open(&renderer, &directory.path().join("missing.mp4"));
    assert_eq!(
        showing.settled(Duration::ZERO, Pace::Still),
        FrameState::Offline
    );
    assert!(showing.video.failure().is_some());
    assert!(showing.video.info().is_none());
}
