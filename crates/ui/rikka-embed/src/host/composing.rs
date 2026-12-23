use std::collections::HashSet;

use rikka_compositor_geometry::{Logical, Point};
use rikka_compositor_seat::CursorImage;
use rikka_compositor_surface::{PlacedSurface, SurfaceId};
use rikka_types::{CursorShape, Rect};

use crate::host::Host;
use crate::host::input::shape;
use crate::shared::{Cursor, Layer};

#[derive(Clone, Copy, Debug)]
pub(super) struct Root {
    pub(super) surface: SurfaceId,
    pub(super) at: Point<i32, Logical>,
    pub(super) blocked: bool,
}

impl Host {
    pub(super) fn compose(&mut self) {
        self.roots = self.shown_roots();
        let mut placed = Vec::new();
        for root in &self.roots {
            placed.extend(
                self.surfaces
                    .tree(root.surface)
                    .map(|member| PlacedSurface {
                        surface: member.surface,
                        location: member.location + root.at,
                    }),
            );
        }
        let before: HashSet<SurfaceId> = self.placed.iter().map(|placed| placed.surface).collect();
        self.placed = placed;
        self.settle_presence(&before);

        let layers = self
            .placed
            .iter()
            .filter_map(|placed| self.layer(*placed))
            .collect();
        let cursor = self.cursor();
        let text = self.text_target();
        {
            let mut looks = self.shared.looks();
            looks.layers = layers;
            looks.cursor = cursor;
            looks.text = text;
            looks.locked = self.input.locked;
        }
        self.shared.repaint();
    }

    fn settle_presence(&mut self, before: &HashSet<SurfaceId>) {
        for root in &self.roots {
            self.surfaces
                .set_main_output(root.surface, Some(self.output));
        }
        for placed in &self.placed {
            let surface = placed.surface;
            self.surfaces
                .set_preferred_scale(surface, self.fit.room().scale);
            if before.contains(&surface) {
                continue;
            }
            let Some(client) = self.surfaces.get(surface).map(|state| state.client()) else {
                continue;
            };
            for resource in self.outputs.resources(self.output, client) {
                self.surfaces.enter(surface, &resource);
            }
        }
    }

    fn layer(&self, placed: PlacedSurface) -> Option<Layer> {
        let state = self.surfaces.get(placed.surface)?;
        let pixels = self.pictures.of(placed.surface)?.clone();
        let (size, buffer) = (state.size()?, state.buffer_size()?);
        let source = state.source_in_buffer()?;
        let across = f64::from(size.w) / source.size.w;
        let down = f64::from(size.h) / source.size.h;
        let (x, y) = (f64::from(placed.location.x), f64::from(placed.location.y));
        Some(Layer {
            pixels,
            shown: self
                .fit
                .shown(rect(x, y, f64::from(size.w), f64::from(size.h))),
            whole: self.fit.shown(rect(
                x - source.loc.x * across,
                y - source.loc.y * down,
                f64::from(buffer.w) * across,
                f64::from(buffer.h) * down,
            )),
            alpha: state.alpha() as f32,
        })
    }

    fn cursor(&self) -> Cursor {
        match self.input.cursor {
            CursorImage::Hidden => Cursor::Shape(CursorShape::Hidden),
            CursorImage::Shape(named) => Cursor::Shape(shape(named)),
            CursorImage::Surface { surface, hotspot } => {
                let layer = self.layer(PlacedSurface {
                    surface,
                    location: Point::zero(),
                });
                match layer {
                    Some(layer) => Cursor::Drawn {
                        layer,
                        hotspot: self
                            .fit
                            .shown(rect(f64::from(hotspot.x), f64::from(hotspot.y), 0.0, 0.0))
                            .origin,
                    },
                    None => Cursor::Shape(CursorShape::Hidden),
                }
            }
        }
    }
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect::new(x as f32, y as f32, width as f32, height as f32)
}
