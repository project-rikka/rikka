use crate::orientation::Orientation;
use crate::pixels::{Pixels, Sample, by_depth};
use crate::raster::Image;

const BAND_ROWS: usize = 16;

impl Image {
    pub fn apply_orientation(&mut self, orientation: Orientation) {
        if orientation == Orientation::Upright {
            return;
        }
        let (width, height) = self.dimensions();
        let channels = usize::from(self.color().channel_count());
        let size = (width as usize, height as usize);
        let pixels = by_depth!(&self.pixels, samples => {
            oriented(samples, size, channels, orientation)
        });
        match orientation.swaps_axes() {
            true => self.replace_pixels(height, width, pixels),
            false => self.replace_pixels(width, height, pixels),
        }
    }
}

#[derive(Clone, Copy)]
struct Reversed {
    columns: bool,
    rows: bool,
}

impl Reversed {
    const fn of(orientation: Orientation) -> Reversed {
        let (columns, rows) = match orientation {
            Orientation::Upright | Orientation::Rotate90FlipHorizontal => (false, false),
            Orientation::FlipHorizontal | Orientation::Rotate270 => (true, false),
            Orientation::FlipVertical | Orientation::Rotate90 => (false, true),
            Orientation::Rotate180 | Orientation::Rotate270FlipHorizontal => (true, true),
        };
        Reversed { columns, rows }
    }
}

fn oriented<S: Sample>(
    samples: &[S],
    size: (usize, usize),
    channels: usize,
    orientation: Orientation,
) -> Pixels {
    S::wrap(match channels {
        1 => turned::<S, 1>(samples, size, orientation),
        2 => turned::<S, 2>(samples, size, orientation),
        3 => turned::<S, 3>(samples, size, orientation),
        _ => turned::<S, 4>(samples, size, orientation),
    })
}

fn turned<S: Sample, const C: usize>(
    samples: &[S],
    (width, height): (usize, usize),
    orientation: Orientation,
) -> Vec<S> {
    let source = samples.as_chunks::<C>().0;
    let reversed = Reversed::of(orientation);
    let mut out = vec![[S::default(); C]; source.len()];
    match orientation.swaps_axes() {
        true => transposed(source, &mut out, (width, height), reversed),
        false => mirrored(source, &mut out, (width, height), reversed),
    }
    out.into_flattened()
}

fn mirrored<P: Copy>(
    source: &[P],
    out: &mut [P],
    (width, height): (usize, usize),
    reversed: Reversed,
) {
    for (y, target) in out.chunks_exact_mut(width).enumerate() {
        let from = match reversed.rows {
            true => height - 1 - y,
            false => y,
        };
        let line = &source[from * width..(from + 1) * width];
        match reversed.columns {
            true => {
                for (pixel, &mirror) in target.iter_mut().zip(line.iter().rev()) {
                    *pixel = mirror;
                }
            }
            false => target.copy_from_slice(line),
        }
    }
}

fn transposed<P: Copy>(
    source: &[P],
    out: &mut [P],
    (width, height): (usize, usize),
    reversed: Reversed,
) {
    for (band, targets) in out.chunks_mut(height * BAND_ROWS).enumerate() {
        let first = band * BAND_ROWS;
        let rows = targets.len() / height;
        for x in 0..height {
            let from = match reversed.rows {
                true => height - 1 - x,
                false => x,
            };
            let line = &source[from * width..(from + 1) * width];
            for row in 0..rows {
                let column = match reversed.columns {
                    true => width - 1 - (first + row),
                    false => first + row,
                };
                targets[row * height + x] = line[column];
            }
        }
    }
}
