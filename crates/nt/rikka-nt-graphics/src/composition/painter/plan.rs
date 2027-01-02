use rikka_nt_motion::Way;
use rikka_nt_motion::area::{EVERYWHERE, overlap};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use rikka_vulkan::vk;

use super::super::picture::{Blend, Contents, Fill, Picture, Piece, Shape, Source};
use super::super::surfaces::Surface;
use super::images::{Sheet, Sheets};
use super::raw::{self, GRADIENT, NO_IMAGE, Quad, RawClip, RawFilter, RawStop, flag};
use crate::color::ColorSpace;
use crate::gpu::{Device, Error, Timeline};
use crate::swapchain::{self, Borrowed, IMAGE_FORMAT};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Target {
    Whole,
    Sheet(usize),
}

#[derive(Debug)]
pub(super) enum Step {
    Draw {
        to: Target,
        extent: [u32; 2],
        is_fresh: bool,
        runs: Vec<(Blend, Range<u32>)>,
    },
    Filter {
        to: Target,
        extent: [u32; 2],
        number: u32,
    },
    Fill {
        to: Target,
        extent: [u32; 2],
        start: usize,
    },
    Copy {
        from: Target,
        corner: [i32; 2],
        to: Target,
        extent: [u32; 2],
    },
}

#[derive(Clone, Copy, Debug)]
struct Drawn {
    image: u32,
    share: [f32; 2],
    texel: [f32; 2],
}

#[derive(Clone, Copy, Debug)]
struct Ground {
    target: Target,
    extent: [u32; 2],
    corner: [f32; 2],
}

pub(super) struct Plan<'painter> {
    device: &'static Device,
    timeline: &'painter Timeline,
    pool: &'painter mut Sheets,
    pub(super) steps: Vec<Step>,
    pub(super) quads: Vec<Quad>,
    pub(super) clips: Vec<RawClip>,
    pub(super) stops: Vec<RawStop>,
    pub(super) filters: Vec<RawFilter>,
    pub(super) bytes: Vec<u8>,
    pub(super) images: Vec<vk::ImageViewCreateInfo<'static>>,
    pub(super) sheets: Vec<Sheet>,
    pub(super) borrowed: Vec<Borrowed>,
    known: HashMap<u32, (u32, u32)>,
    drawn: HashMap<*const Picture, Drawn>,
}

fn seen(image: vk::Image, format: vk::Format) -> vk::ImageViewCreateInfo<'static> {
    vk::ImageViewCreateInfo::default()
        .image(image)
        .view_type(vk::ImageViewType::TYPE_2D)
        .format(format)
        .subresource_range(swapchain::COLOR)
}

impl<'painter> Plan<'painter> {
    pub(super) fn new(
        device: &'static Device,
        timeline: &'painter Timeline,
        pool: &'painter mut Sheets,
    ) -> Self {
        Self {
            device,
            timeline,
            pool,
            steps: Vec::new(),
            quads: Vec::new(),
            clips: Vec::new(),
            stops: Vec::new(),
            filters: Vec::new(),
            bytes: Vec::new(),
            images: Vec::new(),
            sheets: Vec::new(),
            borrowed: Vec::new(),
            known: HashMap::new(),
            drawn: HashMap::new(),
        }
    }

    pub(super) fn whole(
        &mut self,
        shapes: &[Shape],
        extent: [u32; 2],
        corner: [f32; 2],
    ) -> Result<(), Error> {
        let own = Ground {
            target: Target::Whole,
            extent,
            corner,
        };
        self.draw(shapes, own, own)
    }

    fn draw(&mut self, shapes: &[Shape], own: Ground, ground: Ground) -> Result<(), Error> {
        let mut quads: Vec<(Blend, Quad)> = Vec::new();
        let mut is_fresh = true;
        for shape in shapes {
            if shape.sees_beneath() && own.target == ground.target {
                self.flush(&mut quads, own, &mut is_fresh);
            }
            if let Some(quad) = self.quad(shape, own.corner, ground)? {
                quads.push((shape.blend, quad));
            }
        }
        self.flush(&mut quads, own, &mut is_fresh);
        if is_fresh {
            self.steps.push(Step::Draw {
                to: own.target,
                extent: own.extent,
                is_fresh,
                runs: Vec::new(),
            });
        }
        Ok(())
    }

    fn flush(&mut self, quads: &mut Vec<(Blend, Quad)>, own: Ground, is_fresh: &mut bool) {
        if quads.is_empty() {
            return;
        }
        let mut runs: Vec<(Blend, Range<u32>)> = Vec::new();
        for (blend, quad) in quads.drain(..) {
            let number = self.quads.len() as u32;
            self.quads.push(quad);
            match runs.last_mut() {
                Some((last, range)) if *last == blend => range.end = number + 1,
                _ => runs.push((blend, number..number + 1)),
            }
        }
        self.steps.push(Step::Draw {
            to: own.target,
            extent: own.extent,
            is_fresh: std::mem::take(is_fresh),
            runs,
        });
    }

    fn take(&mut self, extent: [u32; 2]) -> Result<(Target, Drawn), Error> {
        let sheet = self.pool.take(self.device, self.timeline, extent)?;
        let texel = sheet.extent.map(|len| 1.0 / len as f32);
        let drawn = Drawn {
            image: self.images.len() as u32,
            share: [extent[0] as f32 * texel[0], extent[1] as f32 * texel[1]],
            texel,
        };
        self.images.push(seen(sheet.image.raw, IMAGE_FORMAT));
        self.sheets.push(sheet);
        Ok((Target::Sheet(self.sheets.len() - 1), drawn))
    }

    fn picture(&mut self, picture: &Arc<Picture>, ground: Ground) -> Result<Drawn, Error> {
        let key = Arc::as_ptr(picture);
        if let Some(drawn) = self.drawn.get(&key) {
            return Ok(*drawn);
        }
        let extent = picture.extent;
        let drawn = match &picture.contents {
            Contents::Shapes {
                shapes,
                corner,
                is_ground,
            } => {
                let (target, drawn) = self.take(extent)?;
                let own = Ground {
                    target,
                    extent,
                    corner: *corner,
                };
                self.draw(shapes, own, if *is_ground { own } else { ground })?;
                drawn
            }
            Contents::Filter(filter, inputs) => {
                let inputs = inputs
                    .iter()
                    .map(|input| self.picture(input, ground))
                    .collect::<Result<Vec<_>, _>>()?;
                let (target, drawn) = self.take(extent)?;
                let mut raw = RawFilter::new(filter);
                raw.what[3] = inputs.len() as u32;
                for (index, input) in inputs.iter().take(2).enumerate() {
                    raw.images[index] = input.image;
                    raw.shares[index * 2..index * 2 + 2].copy_from_slice(&input.share);
                    raw.texels[index * 2..index * 2 + 2].copy_from_slice(&input.texel);
                }
                self.steps.push(Step::Filter {
                    to: target,
                    extent,
                    number: self.filters.len() as u32,
                });
                self.filters.push(raw);
                drawn
            }
            Contents::Coverage(coverage) => {
                let (target, drawn) = self.take(extent)?;
                self.steps.push(Step::Fill {
                    to: target,
                    extent,
                    start: self.bytes.len(),
                });
                self.bytes
                    .extend(coverage.iter().flat_map(|strength| [*strength; 4]));
                drawn
            }
            Contents::Beneath(corner) => {
                let (target, drawn) = self.take(extent)?;
                let corner = [0, 1].map(|axis| corner[axis] - ground.corner[axis] as i32);
                self.steps.push(Step::Copy {
                    from: ground.target,
                    corner,
                    to: target,
                    extent,
                });
                drawn
            }
        };
        self.drawn.insert(key, drawn);
        Ok(drawn)
    }

    fn surface(&mut self, surface: &Surface) -> Option<(u32, u32)> {
        if let Some(known) = self.known.get(&surface.number()) {
            return Some(*known);
        }
        let mut flags = 0;
        let image = match surface.canvas.contents() {
            Some(contents) => {
                if contents.format == vk::Format::R16G16B16A16_SFLOAT {
                    flags |= flag::IS_LINEAR;
                }
                seen(contents.image, contents.format)
            }
            None => {
                let borrowed = swapchain::borrow(surface.destination())?;
                let image = seen(borrowed.image, borrowed.format);
                flags |= match borrowed.space {
                    ColorSpace::Srgb => 0,
                    ColorSpace::ScRgb => flag::IS_LINEAR,
                    ColorSpace::Hdr10 => flag::IS_HDR10,
                };
                self.borrowed.push(borrowed);
                image
            }
        };
        let found = (self.images.len() as u32, flags);
        self.images.push(image);
        self.known.insert(surface.number(), found);
        Some(found)
    }

    fn fill(
        &mut self,
        fill: &Fill,
        area: [f32; 4],
        ground: Ground,
    ) -> Result<Option<Filling>, Error> {
        let piece = fill.piece.unwrap_or_else(|| Piece::onto(area));
        Ok(match &fill.source {
            Source::Surface(bitmap) => {
                self.surface(&bitmap.surface)
                    .map(|(image, own_flags)| Filling {
                        image,
                        flags: own_flags
                            | if bitmap.is_opaque() {
                                flag::IS_OPAQUE
                            } else {
                                0
                            },
                        piece: piece.in_shares(bitmap.surface.extent().unwrap_or([1; 2])),
                    })
            }
            Source::Picture(picture) => {
                let drawn = self.picture(picture, ground)?;
                let [across, down] = drawn.share;
                let [half_x, half_y] = drawn.texel.map(|texel| texel / 2.0);
                let [left, top, right, bottom] = piece.bounds;
                let bounds = [
                    left * across + half_x,
                    top * down + half_y,
                    right * across - half_x,
                    bottom * down - half_y,
                ];
                let [a, b, c, d, x, y] = piece.way;
                Some(Filling {
                    image: drawn.image,
                    flags: 0,
                    piece: Piece {
                        way: [
                            a * across,
                            b * down,
                            c * across,
                            d * down,
                            x * across,
                            y * down,
                        ],
                        bounds,
                        ..piece
                    },
                })
            }
            Source::Gradient(_) => Some(Filling {
                image: GRADIENT,
                flags: 0,
                piece,
            }),
        })
    }

    fn quad(
        &mut self,
        shape: &Shape,
        corner: [f32; 2],
        ground: Ground,
    ) -> Result<Option<Quad>, Error> {
        const MOST_CLIPS: usize = 255;
        let (Some(area), Some(bounds)) = (shape.area(), shape.bounds()) else {
            return Ok(None);
        };
        let filling = |plan: &mut Self, fill: &Option<Fill>| match fill {
            Some(fill) => plan.fill(fill, area, ground),
            None => Ok(Some(Filling::NONE)),
        };
        let (Some(paint), Some(mask)) = (filling(self, &shape.paint)?, filling(self, &shape.mask)?)
        else {
            return Ok(None);
        };
        let mut flags = paint.flags;
        for (index, is_smooth) in shape.is_smooth.into_iter().enumerate() {
            flags |= u32::from(is_smooth) << index;
        }
        let mut set = |is_on: bool, flag: u32| {
            if is_on {
                flags |= flag;
            }
        };
        set(shape.is_nearest, flag::IS_NEAREST);
        set(shape.blend == Blend::Least, flag::IS_LEAST);
        set(paint.piece.is_alone, flag::PAINT_IS_ALONE);
        set(mask.piece.is_alone, flag::MASK_IS_ALONE);
        let first = self.clips.len() as u32;
        let clips = &shape.clips[..shape.clips.len().min(MOST_CLIPS)];
        self.clips
            .extend(clips.iter().map(|clip| RawClip::new(clip, corner)));
        let mut course = ([0.0; 4], [0.0; 4]);
        let mut gradient = [0; 4];
        if let Some(Source::Gradient(shown)) = shape.paint.as_ref().map(|fill| &fill.source) {
            let (own, origin, flags) = raw::course_of(shown);
            course = (own, origin);
            gradient = [self.stops.len() as u32, shown.stops.len() as u32, flags, 0];
            self.stops
                .extend(shown.stops.iter().map(|(place, color)| RawStop {
                    color: *color,
                    place: [*place, 0.0, 0.0, 0.0],
                }));
        }
        const MARGIN: f32 = 2.0;
        let margin = if shape.clip == EVERYWHERE {
            MARGIN
        } else {
            0.0
        };
        let [left, top, right, bottom] = overlap(bounds, shape.clip);
        let [a, b, c, d, paint_x, paint_y] = paint.piece.way;
        let [mask_a, mask_b, mask_c, mask_d, mask_x, mask_y] = mask.piece.way;
        Ok(Some(Quad {
            area,
            way: raw::rows(shape.way.then(Way::offset(-corner[0], -corner[1]))),
            color: shape.color,
            paint_way: [a, b, c, d],
            paint_bounds: paint.piece.bounds,
            mask_way: [mask_a, mask_b, mask_c, mask_d],
            mask_bounds: mask.piece.bounds,
            shifts: [paint_x, paint_y, mask_x, mask_y],
            clip: [
                left - corner[0] - margin,
                top - corner[1] - margin,
                right - corner[0] + margin,
                bottom - corner[1] + margin,
            ],
            course: course.0,
            origin: course.1,
            what: [
                paint.image,
                mask.image,
                flags,
                first << 8 | clips.len() as u32,
            ],
            gradient,
        }))
    }
}

struct Filling {
    image: u32,
    flags: u32,
    piece: Piece,
}

impl Filling {
    const NONE: Self = Self {
        image: NO_IMAGE,
        flags: 0,
        piece: Piece {
            way: [0.0; 6],
            bounds: [0.0; 4],
            is_alone: false,
            is_in_texels: false,
        },
    };
}
