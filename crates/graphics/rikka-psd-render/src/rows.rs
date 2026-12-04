use std::ops::Range;

use rikka_parallel::{Parallel, Threads};

use crate::raster::Raster;

const PIXELS_PER_WORKER: usize = 1 << 16;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Rows {
    parallel: Parallel,
}

pub(crate) struct RowMut<'a> {
    pub(crate) y: i32,
    left: i32,
    stride: usize,
    pixels: &'a mut [f32],
}

impl RowMut<'_> {
    pub(crate) fn span(&mut self, columns: Range<i32>) -> &mut [f32] {
        let start = (columns.start - self.left) as usize * self.stride;
        &mut self.pixels[start..start + columns.len() * self.stride]
    }
}

impl Rows {
    pub(crate) fn new(threads: Threads) -> Rows {
        Rows {
            parallel: Parallel::new("rikka-psd-render").threads(threads),
        }
    }

    pub(crate) fn each<S>(
        &self,
        raster: &mut Raster,
        rows: Range<i32>,
        scratch: impl Fn() -> S + Sync,
        work: impl Fn(&mut S, RowMut<'_>) + Sync,
    ) {
        let (left, stride) = (raster.bounds.left, raster.stride());
        self.bands(raster, rows, 1, scratch, |scratch, rows, pixels| {
            work(
                scratch,
                RowMut {
                    y: rows.start,
                    left,
                    stride,
                    pixels,
                },
            );
        });
    }

    pub(crate) fn bands<S>(
        &self,
        raster: &mut Raster,
        rows: Range<i32>,
        band: usize,
        scratch: impl Fn() -> S + Sync,
        work: impl Fn(&mut S, Range<i32>, &mut [f32]) + Sync,
    ) {
        let bounds = raster.bounds;
        let (top, bottom) = (rows.start.max(bounds.top), rows.end.min(bounds.bottom));
        let width = bounds.width() as usize;
        if top >= bottom || width == 0 {
            return;
        }
        let row = width * raster.stride();
        let first = (top - bounds.top) as usize;
        let count = (bottom - top) as usize;
        let bands = count.div_ceil(band);
        let parallel = self
            .parallel
            .grain(PIXELS_PER_WORKER.div_ceil(width * band));
        let shares = parallel.ranges(bands);
        let pieces: Vec<Range<usize>> = shares
            .iter()
            .map(|share| (share.start * band).min(count) * row..(share.end * band).min(count) * row)
            .collect();
        let data = &mut raster.data[first * row..(first + count) * row];
        parallel.split_mut(data, &pieces, |share, piece| {
            let mut scratch = scratch();
            let start = top + (shares[share].start * band) as i32;
            for (index, pixels) in piece.chunks_mut(band * row).enumerate() {
                let from = start + (index * band) as i32;
                let rows = from..from + (pixels.len() / row) as i32;
                work(&mut scratch, rows, pixels);
            }
        });
    }

    pub(crate) fn map<T: Send, R: Send>(
        &self,
        items: Vec<T>,
        work: impl Fn(T) -> R + Sync,
    ) -> Vec<R> {
        self.parallel.map(items, work)
    }

    pub(crate) fn fill<T: Send>(
        &self,
        output: &mut [T],
        grain: usize,
        work: impl Fn(usize, &mut T) + Sync,
    ) {
        self.parallel.grain(grain).fill(output, work);
    }

    pub(crate) fn chunks<R: Send>(
        &self,
        len: usize,
        grain: usize,
        work: impl Fn(Range<usize>) -> R + Sync,
    ) -> Vec<R> {
        self.parallel.grain(grain).map_chunks(len, work)
    }
}
