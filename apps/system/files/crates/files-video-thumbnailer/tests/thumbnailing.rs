use std::path::Path;
use std::process::Command;

use rikka_video::{EncoderBackend, EncoderConfig, VideoEncoder};

const THUMBNAILER: &str = env!("CARGO_BIN_EXE_rikka-video-thumbnailer");
const WIDTH: u32 = 320;
const HEIGHT: u32 = 180;

fn clip(path: &Path) -> bool {
    let config = EncoderConfig::new(WIDTH, HEIGHT)
        .frame_rate(10)
        .backend(EncoderBackend::Software);
    let Ok(mut encoder) = VideoEncoder::new(None, path, config)
        .inspect_err(|error| eprintln!("skipping: nothing can encode here ({error})"))
    else {
        return false;
    };
    let frame: Vec<u8> = (0..WIDTH * HEIGHT)
        .flat_map(|index| {
            let shade = u8::try_from(index % WIDTH * 255 / WIDTH).unwrap_or(u8::MAX);
            [shade, 255 - shade, 128, 255]
        })
        .collect();
    for _ in 0..30 {
        encoder.push_frame(&frame).expect("push frame");
    }
    encoder.finish().expect("finish");
    true
}

fn thumbnailed(size: &str, input: &Path, output: &Path) -> bool {
    Command::new(THUMBNAILER)
        .args(["-s", size])
        .arg(input)
        .arg(output)
        .status()
        .expect("run thumbnailer")
        .success()
}

#[test]
fn video_thumbnail_fits_requested_size() {
    let directory = tempfile::tempdir().expect("create directory");
    let video = directory.path().join("clip.mp4");
    if !clip(&video) {
        return;
    }
    let output = directory.path().join("clip.png");

    assert!(thumbnailed("128", &video, &output));

    let made = rikka_image::read(&output).decode().expect("decode png");
    assert_eq!(made.dimensions(), (128, 72));
}

#[test]
fn picture_ffmpeg_decodes_is_thumbnailed() {
    let directory = tempfile::tempdir().expect("create directory");
    let picture = directory.path().join("picture.tif");
    let pixels = vec![200; (WIDTH * HEIGHT * 3) as usize];
    rikka_image::Image::from_rgb8(WIDTH, HEIGHT, pixels)
        .expect("build picture")
        .save(&picture)
        .expect("write picture");
    let output = directory.path().join("picture.png");

    assert!(thumbnailed("128", &picture, &output));

    let made = rikka_image::read(&output).decode().expect("decode png");
    assert_eq!(made.dimensions(), (128, 72));
}

#[test]
fn input_is_opened_only_once_confined() {
    let directory = tempfile::tempdir().expect("create directory");
    let input = directory.path().join("clip.mp4");
    rustix::fs::mkfifoat(
        rustix::fs::CWD,
        &input,
        rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR,
    )
    .expect("create a pipe");
    let mut thumbnailer = Command::new(THUMBNAILER)
        .args(["-s", "128"])
        .arg(&input)
        .arg(directory.path().join("clip.png"))
        .spawn()
        .expect("run thumbnailer");

    let opened = std::fs::OpenOptions::new()
        .write(true)
        .open(&input)
        .expect("the thumbnailer opens its input");
    let status = std::fs::read_to_string(format!("/proc/{}/status", thumbnailer.id()))
        .expect("the thumbnailer is running");
    drop(opened);
    thumbnailer.kill().expect("stop thumbnailer");
    thumbnailer.wait().expect("reap thumbnailer");

    let field = |name: &str| {
        status
            .lines()
            .find_map(|line| line.strip_prefix(name))
            .map(str::trim)
    };
    assert_eq!(field("NoNewPrivs:"), Some("1"));
    assert_eq!(field("Seccomp:"), Some("2"));
}
