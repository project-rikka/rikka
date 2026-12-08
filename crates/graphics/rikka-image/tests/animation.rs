use std::time::Duration;

use gif::{ColorOutput, DecodeOptions, DisposalMethod, Encoder, Repeat};
use rikka_image::{ColorType, Error, Frame, GifWriter, Loops, read};
use rikka_types::Color;

use crate::support::{close, solid};

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];
const CLEAR: [u8; 4] = [0, 0, 0, 0];
const PALETTE: [u8; 12] = [255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255];

fn animation(colors: &[Color], delay_ms: u16) -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut encoder = Encoder::new(&mut bytes, 8, 8, &[]).expect("starts");
        encoder.set_repeat(Repeat::Infinite).expect("set repeat");
        for &color in colors {
            let mut pixels = solid(8, 8, color, ColorType::Rgba8).into_rgba8();
            let mut frame = gif::Frame::from_rgba_speed(8, 8, &mut pixels, 10);
            frame.delay = delay_ms / 10;
            encoder.write_frame(&frame).expect("encode frame");
        }
    }
    bytes
}

struct Piece {
    left: u16,
    top: u16,
    width: u16,
    height: u16,
    indices: Vec<u8>,
    transparent: Option<u8>,
    dispose: DisposalMethod,
}

fn pieces(canvas: (u16, u16), pieces: Vec<Piece>) -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut encoder = Encoder::new(&mut bytes, canvas.0, canvas.1, &PALETTE).expect("starts");
        for piece in pieces {
            let mut frame = gif::Frame::from_indexed_pixels(
                piece.width,
                piece.height,
                piece.indices,
                piece.transparent,
            );
            frame.left = piece.left;
            frame.top = piece.top;
            frame.dispose = piece.dispose;
            frame.delay = 5;
            encoder.write_frame(&frame).expect("encode frame");
        }
    }
    bytes
}

fn pixels(frame: &Frame) -> Vec<[u8; 4]> {
    frame.image().rgba8().as_chunks::<4>().0.to_vec()
}

#[test]
fn frames_are_placed_keyed_and_disposed_on_the_canvas() {
    let bytes = pieces(
        (4, 4),
        vec![
            Piece {
                left: 0,
                top: 0,
                width: 4,
                height: 4,
                indices: vec![0; 16],
                transparent: None,
                dispose: DisposalMethod::Keep,
            },
            Piece {
                left: 1,
                top: 1,
                width: 2,
                height: 2,
                indices: vec![2, 2, 2, 3],
                transparent: Some(3),
                dispose: DisposalMethod::Background,
            },
            Piece {
                left: 0,
                top: 0,
                width: 1,
                height: 1,
                indices: vec![1],
                transparent: None,
                dispose: DisposalMethod::Previous,
            },
            Piece {
                left: 3,
                top: 3,
                width: 4,
                height: 4,
                indices: vec![3; 16],
                transparent: None,
                dispose: DisposalMethod::Keep,
            },
        ],
    );

    let animation = read(&bytes).animation().expect("decodes");

    assert_eq!(animation.loops(), Loops::Finite(1));
    let frames: Vec<Vec<[u8; 4]>> = animation.frames().iter().map(pixels).collect();
    assert_eq!(frames[0], vec![RED; 16]);
    let mut patched = vec![RED; 16];
    patched[5] = BLUE;
    patched[6] = BLUE;
    patched[9] = BLUE;
    assert_eq!(frames[1], patched);
    let mut cleared = vec![RED; 16];
    for at in [5, 6, 9, 10] {
        cleared[at] = CLEAR;
    }
    let mut marked = cleared.clone();
    marked[0] = GREEN;
    assert_eq!(frames[2], marked);
    let mut clipped = cleared;
    clipped[15] = WHITE;
    assert_eq!(frames[3], clipped);
}

#[test]
fn animation_frames_count_against_alloc_limit() {
    let bytes = animation(&[Color::WHITE, Color::BLACK, Color::WHITE], 40);

    let error = read(&bytes)
        .max_alloc(600)
        .animation()
        .expect_err("frames exceed alloc limit");

    assert!(matches!(error, Error::LimitsExceeded(_)), "{error:?}");
}

#[test]
fn frames_larger_than_the_canvas_cost_only_the_canvas() {
    const FRAMES: usize = 100;
    let oversized = |_| Piece {
        left: 0,
        top: 0,
        width: 200,
        height: 200,
        indices: vec![1; 200 * 200],
        transparent: None,
        dispose: DisposalMethod::Keep,
    };
    let bytes = pieces((2, 2), (0..FRAMES).map(oversized).collect());

    let animation = read(&bytes)
        .max_alloc(64 << 10)
        .animation()
        .expect("decodes");

    assert_eq!(animation.dimensions(), (2, 2));
    assert_eq!(animation.frame_count(), FRAMES);
    for frame in animation.frames() {
        assert_eq!(pixels(frame), vec![GREEN; 4]);
    }
}

#[test]
fn written_gif_keeps_delays_loops_and_colors_for_any_reader() {
    let red = Color::rgb(1.0, 0.0, 0.0);
    let blue = Color::rgb(0.0, 0.0, 1.0);
    let folder = tempfile::tempdir().expect("create temp dir");
    let path = folder.path().join("clip.gif");

    let mut writer = GifWriter::create(&path, 8, 8, Loops::Finite(3)).expect("creates");
    for (color, delay) in [(red, 120), (blue, 40)] {
        let frame = Frame::new(
            solid(8, 8, color, ColorType::Rgb8),
            Duration::from_millis(delay),
        );
        writer.push(frame).expect("write frame");
    }
    let wrong = Frame::new(solid(4, 4, red, ColorType::Rgb8), Duration::ZERO);
    assert!(matches!(writer.push(wrong), Err(Error::InvalidSize { .. })));
    writer.finish().expect("finishes");
    let bytes = std::fs::read(&path).expect("written file reads");

    let animation = read(&bytes).animation().expect("decodes");
    assert_eq!(animation.frame_count(), 2);
    assert_eq!(animation.loops(), Loops::Finite(3));
    assert_eq!(animation.frames()[0].delay(), Duration::from_millis(120));
    assert_eq!(animation.frames()[1].delay(), Duration::from_millis(40));
    assert!(close(
        animation.frames()[1].image().pixel(4, 4).expect("inside"),
        blue
    ));

    let mut options = DecodeOptions::new();
    options.set_color_output(ColorOutput::RGBA);
    let mut oracle = options.read_info(&bytes[..]).expect("oracle reads");
    assert_eq!((oracle.width(), oracle.height()), (8, 8));
    let first = oracle
        .read_next_frame()
        .expect("oracle decodes")
        .expect("first frame");
    assert_eq!(first.delay, 12);
    assert_eq!(first.buffer.as_chunks::<4>().0, [RED; 64]);
    let second = oracle
        .read_next_frame()
        .expect("oracle decodes")
        .expect("second frame");
    assert_eq!(second.buffer.as_chunks::<4>().0, [BLUE; 64]);
    assert_eq!(oracle.repeat(), Repeat::Finite(3));
}
