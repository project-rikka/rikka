use std::time::{Duration, Instant};

use rikka_renderer::{Node, Scene};
use rikka_test_renderer::TestRenderer;
use rikka_types::Rect;
use rikka_video::{EncoderConfig, VideoEncoder};
use rikka_video_play::VideoPlayer;

const WIDTH: u32 = 320;
const HEIGHT: u32 = 240;
const FRAME_TICK: Duration = Duration::from_millis(2);

fn headless_renderer() -> Option<TestRenderer> {
    match rikka_test_renderer::video_renderer("rikka-video-test") {
        Ok(renderer) => Some(renderer),
        Err(err) => {
            eprintln!("skipping: no usable GPU ({err})");
            None
        }
    }
}

fn test_frame(index: u32) -> Vec<u8> {
    let mut pixels = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);
    for _y in 0..HEIGHT {
        for x in 0..WIDTH {
            pixels.extend_from_slice(&[
                (index * 8).min(255) as u8,
                (x * 255 / WIDTH) as u8,
                200,
                255,
            ]);
        }
    }
    pixels
}

#[test]
fn encode_then_decode_roundtrip() {
    let Some(mut renderer) = headless_renderer() else {
        return;
    };

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("roundtrip.mp4");

    let config = EncoderConfig::new(WIDTH, HEIGHT).frame_rate(30);
    let mut encoder =
        VideoEncoder::new(Some(renderer.gpu()), &path, config).expect("encoder creation");
    println!("encoder backend: {:?}", encoder.backend());
    for index in 0..30 {
        encoder.push_frame(&test_frame(index)).expect("push frame");
    }
    let stats = encoder.finish().expect("finish");
    assert_eq!(stats.frames, 30);
    assert!(path.exists(), "output file missing");

    let mut player = VideoPlayer::open(&renderer.uploads(), &path).expect("open");
    assert_eq!(player.info().width, WIDTH);
    assert_eq!(player.info().height, HEIGHT);
    println!(
        "decoding hardware-accelerated: {}",
        player.is_hardware_accelerated()
    );
    player.play();

    let mut scene = Scene::new();
    scene.set_background(rikka_types::Color::BLACK);
    scene.insert(Node::image(
        Rect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32),
        player.texture(),
    ));
    let mut target = renderer
        .create_target(WIDTH, HEIGHT)
        .expect("offscreen target");

    let deadline = Instant::now() + Duration::from_secs(15);
    let mut presented = false;
    while Instant::now() < deadline {
        if player.advance(&renderer.uploads()).expect("advance") {
            scene.notify_texture_updated(player.texture());
            presented = true;
        }
        renderer.draw(&mut scene, &mut target).expect("render");
        if presented {
            break;
        }
        std::thread::sleep(FRAME_TICK);
    }
    assert!(presented, "no frame was presented within the deadline");

    let pixels = renderer.read_pixels(&mut target).expect("read back");
    let center = ((HEIGHT / 2 * WIDTH + WIDTH / 2) * 4) as usize;
    let (r, g, b) = (pixels[center], pixels[center + 1], pixels[center + 2]);
    println!("center pixel: ({r}, {g}, {b})");
    assert!(
        g > 90 && g < 165,
        "green ramp at center should be near 127, got {g}"
    );
    assert!(b > 150, "blue should be near 200, got {b}");

    let deadline = Instant::now() + Duration::from_millis(500);
    let mut frames = 0;
    while Instant::now() < deadline {
        if player.advance(&renderer.uploads()).expect("advance") {
            scene.notify_texture_updated(player.texture());
            renderer.draw(&mut scene, &mut target).expect("render");
            frames += 1;
        }
        std::thread::sleep(FRAME_TICK);
    }
    println!("steady-state frames presented: {frames}");
    assert!(frames > 0, "playback stalled after the first frame");

    renderer.uploads().destroy(player.into_texture());
    rikka_video_play::wait_for_closed_players();
}

#[test]
fn seek_and_loop() {
    let Some(mut renderer) = headless_renderer() else {
        return;
    };
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("seek.mp4");

    let mut encoder = VideoEncoder::new(
        Some(renderer.gpu()),
        &path,
        EncoderConfig::new(WIDTH, HEIGHT).frame_rate(30),
    )
    .expect("encoder creation");
    for index in 0..60 {
        encoder.push_frame(&test_frame(index)).expect("push frame");
    }
    encoder.finish().expect("finish");

    let mut player = VideoPlayer::open(&renderer.uploads(), &path).expect("open");
    player.set_looping(true);
    player.play();
    player.seek(Duration::from_secs(1));

    let mut scene = Scene::new();
    scene.insert(Node::image(
        Rect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32),
        player.texture(),
    ));
    let mut target = renderer
        .create_target(WIDTH, HEIGHT)
        .expect("offscreen target");

    let deadline = Instant::now() + Duration::from_secs(15);
    let mut presented = 0;
    while Instant::now() < deadline && presented < 10 {
        if player.advance(&renderer.uploads()).expect("advance") {
            scene.notify_texture_updated(player.texture());
            presented += 1;
        }
        renderer.draw(&mut scene, &mut target).expect("render");
        std::thread::sleep(FRAME_TICK);
    }
    assert!(presented >= 10, "looping playback after seek stalled");

    renderer.uploads().destroy(player.into_texture());
    rikka_video_play::wait_for_closed_players();
}
