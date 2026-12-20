use std::f32::consts::{FRAC_PI_2, PI};
use std::ops::Range;

use glam::Vec3;
use rikka_parallel::Parallel;
use rikka_types::PixelSize;

use crate::panorama::Packing;
use crate::rig::{BANDS, Eye, Place, Rig, Tile, band, cap, feather};

const CHANNELS: usize = 3;
const SHARE: u16 = 16;
const WHOLE: u32 = (SHARE as u32) * (SHARE as u32);
const STITCHING: Parallel = Parallel::new();

#[derive(Clone, Copy, Debug)]
struct Row {
    sin: f32,
    cos: f32,
    band: f32,
}

#[derive(Clone, Copy, Debug)]
struct Column {
    sin: f32,
    cos: f32,
    slit: f32,
}

#[derive(Clone, Copy, Debug)]
struct Footprint {
    rows: (usize, usize),
    columns: (i64, i64),
}

#[derive(Debug)]
pub struct Stitcher {
    rig: Rig,
    eye: PixelSize,
    rows: Vec<Row>,
    columns: Vec<Column>,
    sums: Vec<u16>,
}

impl Stitcher {
    #[must_use]
    pub fn new(rig: Rig) -> Stitcher {
        let panorama = rig.panorama();
        let frame = rig.frame();
        let eye = panorama.eye(frame);
        let rows = (0..eye.height)
            .map(|y| {
                let pitch = FRAC_PI_2 - (y as f32 + 0.5) / eye.height as f32 * PI;
                Row {
                    sin: pitch.sin(),
                    cos: pitch.cos(),
                    band: (pitch + cap()) / band(),
                }
            })
            .collect();
        let start = -panorama.span() / 2.0;
        let columns = (0..eye.width)
            .map(|x| {
                let yaw = start + (x as f32 + 0.5) / eye.width as f32 * panorama.span();
                let slit = match panorama.is_full_circle() {
                    true => yaw / rig.slit() + 0.5,
                    false => (yaw - start) / rig.slit(),
                };
                Column {
                    sin: yaw.sin(),
                    cos: yaw.cos(),
                    slit,
                }
            })
            .collect();
        let sums = vec![0; frame.width as usize * frame.height as usize * CHANNELS];
        Stitcher {
            rig,
            eye,
            rows,
            columns,
            sums,
        }
    }

    #[must_use]
    pub fn rig(&self) -> &Rig {
        &self.rig
    }

    pub fn add(&mut self, tile: usize, rgba: &[u8]) {
        let side = self.rig.tile_size().width as usize;
        assert_eq!(
            rgba.len(),
            side * side * 4,
            "a tile holds one RGBA8 picture of the rig's tile size"
        );
        let tile = self.rig.tiles()[tile];
        let footprint = self.footprint(&tile);
        for origin in self.origins(tile.eye()) {
            self.accumulate(&tile, footprint, origin, rgba, side);
        }
    }

    pub fn finish(&mut self, rgba: &mut Vec<u8>) {
        let pixels = self.sums.len() / CHANNELS;
        rgba.resize(pixels * 4, 0);
        let ranges: Vec<Range<usize>> = STITCHING
            .ranges(pixels)
            .into_iter()
            .map(|range| range.start * 4..range.end * 4)
            .collect();
        let sums = &self.sums;
        STITCHING.split_mut(rgba, &ranges, |index, piece| {
            let first = ranges[index].start / 4;
            for (offset, pixel) in piece.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let at = (first + offset) * CHANNELS;
                for (channel, sum) in pixel.iter_mut().zip(&sums[at..at + CHANNELS]) {
                    *channel = ((u32::from(*sum) + WHOLE / 2) / WHOLE) as u8;
                }
                pixel[3] = u8::MAX;
            }
        });
        self.sums.fill(0);
    }

    fn origins(&self, eye: Eye) -> Vec<(usize, usize)> {
        let (width, height) = (self.eye.width as usize, self.eye.height as usize);
        let second = match self.rig.panorama().packing() {
            Packing::Mono => return vec![(0, 0)],
            Packing::TopBottom => (0, height),
            Packing::SideBySide => (width, 0),
        };
        match eye {
            Eye::Left => vec![(0, 0)],
            Eye::Right => vec![second],
            Eye::Centre => vec![(0, 0), second],
        }
    }

    fn footprint(&self, tile: &Tile) -> Footprint {
        let (width, height) = (self.eye.width as f32, self.eye.height as f32);
        let reach = feather();
        let region = tile.place().region();
        let lowest = match region {
            0 => -FRAC_PI_2,
            region => (region - 1) as f32 * band() - cap() - reach,
        };
        let highest = match region {
            region if region > BANDS => FRAC_PI_2,
            region => region as f32 * band() - cap() + reach,
        };
        let row = |pitch: f32| (FRAC_PI_2 - pitch) / PI * height - 0.5;
        let rows = (
            row(highest).floor().max(0.0) as usize,
            ((row(lowest).ceil() + 1.0).max(0.0) as usize).min(self.eye.height as usize),
        );
        let columns = match tile.place() {
            Place::Band { column, .. } => {
                let panorama = self.rig.panorama();
                let span = panorama.span();
                let slit = self.rig.slit();
                let start = match panorama.is_full_circle() {
                    true => -slit / 2.0,
                    false => 0.0,
                };
                let x = |yaw: f32| yaw / span * width - 0.5;
                let first = x(start + column as f32 * slit - reach).floor() as i64;
                let last = x(start + (column + 1) as f32 * slit + reach).ceil() as i64 + 1;
                let first = match panorama.is_full_circle() {
                    true => first + width as i64 / 2,
                    false => first.max(0),
                };
                let last = match panorama.is_full_circle() {
                    true => last + width as i64 / 2,
                    false => last.min(width as i64),
                };
                (first, last.min(first + width as i64))
            }
            Place::South | Place::North => (0, width as i64),
        };
        Footprint { rows, columns }
    }

    fn accumulate(
        &mut self,
        tile: &Tile,
        footprint: Footprint,
        (left, top): (usize, usize),
        rgba: &[u8],
        side: usize,
    ) {
        let frame_width = self.rig.frame().width as usize;
        let stride = frame_width * CHANNELS;
        let (first, last) = footprint.rows;
        if first >= last {
            return;
        }
        let window = &mut self.sums[(top + first) * stride..(top + last) * stride];
        let ranges: Vec<Range<usize>> = STITCHING
            .ranges(last - first)
            .into_iter()
            .map(|range| range.start * stride..range.end * stride)
            .collect();
        let sampler = Sampler::new(tile, side, rgba);
        let weights = Weights::new(&self.rig, tile);
        let (rows, columns) = (&self.rows, &self.columns);
        let eye_width = self.eye.width as i64;
        STITCHING.split_mut(window, &ranges, |index, piece| {
            let start = first + ranges[index].start / stride;
            for (offset, sums) in piece.chunks_exact_mut(stride).enumerate() {
                let row = rows[start + offset];
                let vertical = weights.vertical(row.band);
                if vertical == 0 {
                    continue;
                }
                for x in footprint.columns.0..footprint.columns.1 {
                    let x = x.rem_euclid(eye_width) as usize;
                    let column = columns[x];
                    let share = u32::from(vertical) * u32::from(weights.horizontal(column.slit));
                    if share == 0 {
                        continue;
                    }
                    let direction = Vec3::new(column.sin * row.cos, row.sin, -column.cos * row.cos);
                    let Some(sample) = sampler.sample(direction) else {
                        continue;
                    };
                    let at = (left + x) * CHANNELS;
                    for (sum, value) in sums[at..at + CHANNELS].iter_mut().zip(sample) {
                        *sum += (share as f32 * value + 0.5) as u16;
                    }
                }
            }
        });
    }
}

struct Sampler<'a> {
    right: Vec3,
    up: Vec3,
    forward: Vec3,
    focal: f32,
    side: usize,
    rgba: &'a [u8],
}

impl<'a> Sampler<'a> {
    fn new(tile: &Tile, side: usize, rgba: &'a [u8]) -> Sampler<'a> {
        let turn = tile.turn();
        Sampler {
            right: turn.x_axis,
            up: turn.y_axis,
            forward: -turn.z_axis,
            focal: 1.0 / (crate::rig::field() / 2.0).tan(),
            side,
            rgba,
        }
    }

    fn sample(&self, direction: Vec3) -> Option<[f32; CHANNELS]> {
        let depth = direction.dot(self.forward);
        if depth <= 0.0 {
            return None;
        }
        let across = direction.dot(self.right) / depth * self.focal;
        let down = direction.dot(self.up) / depth * self.focal;
        let side = self.side as f32;
        let last = side - 1.0;
        let x = ((across + 1.0) * 0.5 * side - 0.5).clamp(0.0, last);
        let y = ((1.0 - down) * 0.5 * side - 0.5).clamp(0.0, last);
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(self.side - 1), (y0 + 1).min(self.side - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let texel = |x: usize, y: usize, channel: usize| {
            f32::from(self.rgba[(y * self.side + x) * 4 + channel])
        };
        Some(std::array::from_fn(|channel| {
            let top = texel(x0, y0, channel) * (1.0 - fx) + texel(x1, y0, channel) * fx;
            let bottom = texel(x0, y1, channel) * (1.0 - fx) + texel(x1, y1, channel) * fx;
            top * (1.0 - fy) + bottom * fy
        }))
    }
}

struct Weights {
    region: usize,
    column: Option<usize>,
    columns: usize,
    wraps: bool,
    vertical_reach: f32,
    horizontal_reach: f32,
}

impl Weights {
    fn new(rig: &Rig, tile: &Tile) -> Weights {
        Weights {
            region: tile.place().region(),
            column: match tile.place() {
                Place::Band { column, .. } => Some(column),
                Place::South | Place::North => None,
            },
            columns: rig.columns(),
            wraps: rig.panorama().is_full_circle(),
            vertical_reach: feather() / band(),
            horizontal_reach: feather() / rig.slit(),
        }
    }

    fn vertical(&self, position: f32) -> u16 {
        let region = self.region;
        let reach = self.vertical_reach;
        let rising = match region {
            0 => SHARE,
            region => ramp((position - (region - 1) as f32 + reach) / (2.0 * reach)),
        };
        let falling = match region > BANDS {
            true => SHARE,
            false => SHARE - ramp((position - region as f32 + reach) / (2.0 * reach)),
        };
        rising.min(falling)
    }

    fn horizontal(&self, position: f32) -> u16 {
        let Some(column) = self.column else {
            return SHARE;
        };
        let reach = self.horizontal_reach;
        let columns = self.columns as f32;
        let offset = position - column as f32;
        let offset = match self.wraps {
            true => {
                let wrapped = offset.rem_euclid(columns);
                match wrapped > columns / 2.0 {
                    true => wrapped - columns,
                    false => wrapped,
                }
            }
            false => offset,
        };
        let rising = match !self.wraps && column == 0 {
            true => SHARE,
            false => ramp((offset + reach) / (2.0 * reach)),
        };
        let falling = match !self.wraps && column + 1 == self.columns {
            true => SHARE,
            false => SHARE - ramp((offset - 1.0 + reach) / (2.0 * reach)),
        };
        rising.min(falling)
    }
}

fn ramp(position: f32) -> u16 {
    (position.clamp(0.0, 1.0) * f32::from(SHARE)).round() as u16
}
