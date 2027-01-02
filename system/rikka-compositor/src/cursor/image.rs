use std::sync::Arc;

use rikka_compositor_seat::CursorShape;
use rikka_image_resample::{Axis, Footprint, Job, Kernel, Resampler, Threads};
use rikka_xcursor::{Cursor, Frame, Theme};

const CHANNELS: usize = 4;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct CursorImage {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) hotspot: (i32, i32),
    rgba: Vec<u8>,
}

impl CursorImage {
    pub(crate) fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    pub(crate) fn argb(&self) -> Vec<u8> {
        swapped(&self.rgba)
    }
}

fn swapped(pixels: &[u8]) -> Vec<u8> {
    pixels
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|[first, second, third, alpha]| [*third, *second, *first, *alpha])
        .collect()
}

pub(crate) fn load(theme: &Theme, shape: CursorShape, size: u32) -> Option<Arc<CursorImage>> {
    let path = std::iter::once(shape.name())
        .chain(shape.alt_names().iter().copied())
        .chain(std::iter::once(CursorShape::Default.name()))
        .chain(CursorShape::Default.alt_names().iter().copied())
        .find_map(|name| theme.find(name))?;
    let cursor = Cursor::read(&path, size)
        .inspect_err(|error| tracing::debug!("cannot read cursor {}: {error}", path.display()))
        .ok()?;
    let nominal = cursor.size.max(1);
    let frame = cursor.frames.into_iter().next()?;
    let frame = match nominal == size {
        true => frame,
        false => resized(&frame, f64::from(size) / f64::from(nominal)),
    };
    Some(Arc::new(CursorImage {
        width: frame.width,
        height: frame.height,
        hotspot: (frame.hotspot.0.cast_signed(), frame.hotspot.1.cast_signed()),
        rgba: swapped(&frame.bgra),
    }))
}

fn resized(frame: &Frame, by: f64) -> Frame {
    let side = |length: u32| (f64::from(length) * by).round().max(1.0) as u32;
    let along = |at: u32, most: u32| ((f64::from(at) * by).round() as u32).min(most - 1);
    let (width, height) = (side(frame.width), side(frame.height));
    let mut bgra = vec![0; width as usize * height as usize * CHANNELS];
    let pitch = frame.width as usize * CHANNELS;
    Resampler::new().resample::<u8, CHANNELS>(
        Job {
            x: Axis::fit(frame.width as usize, width as usize),
            y: Axis::fit(frame.height as usize, height as usize),
            footprint: Footprint::Filtered(Kernel::Bicubic),
            threads: Threads::Calling,
        },
        &mut bgra,
        |row, out| {
            let row = &frame.bgra[row * pitch..(row + 1) * pitch];
            for (channel, byte) in out.iter_mut().zip(row) {
                *channel = f32::from(*byte);
            }
        },
        |blended, out| {
            let (texels, _) = blended.as_chunks::<CHANNELS>();
            for (texel, stored) in texels.iter().zip(out.as_chunks_mut::<CHANNELS>().0) {
                let alpha = texel[3].round().clamp(0.0, 255.0);
                *stored = texel.map(|channel| channel.round().clamp(0.0, alpha) as u8);
            }
        },
    );
    Frame {
        width,
        height,
        hotspot: (
            along(frame.hotspot.0, width),
            along(frame.hotspot.1, height),
        ),
        delay: frame.delay,
        bgra,
    }
}

const FALLBACK_ARROW: [&str; 19] = [
    "X           ",
    "XX          ",
    "X.X         ",
    "X..X        ",
    "X...X       ",
    "X....X      ",
    "X.....X     ",
    "X......X    ",
    "X.......X   ",
    "X........X  ",
    "X.....XXXXX ",
    "X..X..X     ",
    "X.X X..X    ",
    "XX  X..X    ",
    "X    X..X   ",
    "     X..X   ",
    "      X..X  ",
    "      X..X  ",
    "       XX   ",
];

pub(crate) fn fallback() -> Arc<CursorImage> {
    let height = FALLBACK_ARROW.len() as u32;
    let width = FALLBACK_ARROW[0].len() as u32;
    let rgba = FALLBACK_ARROW
        .iter()
        .flat_map(|row| row.bytes())
        .flat_map(|cell| match cell {
            b'X' => [0, 0, 0, 255],
            b'.' => [255, 255, 255, 255],
            _ => [0, 0, 0, 0],
        })
        .collect();
    Arc::new(CursorImage {
        width,
        height,
        hotspot: (0, 0),
        rgba,
    })
}
