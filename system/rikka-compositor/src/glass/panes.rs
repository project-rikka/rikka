use rikka_compositor_geometry::{Logical, Physical, Point, Rect};
use rikka_compositor_output::blur_region;
use rikka_compositor_surface::{SurfaceId, Surfaces};
use rikka_renderer::{BackdropCache, Node, NodeId, Scene};
use rikka_theme::Corner;
use rikka_types::{Color, Rect as SceneRect, RoundedRect};
use rustc_hash::{FxHashMap, FxHashSet};

use super::joints;
use super::painted::Painted;
use super::pane_shapes::{KeyedShapes, PaneShapes};
use super::placed::{Material, Pane, Piece};
use super::repaint::{Occupant, Repaint};
use super::ring::Ring;
use crate::policy::Glass;
use crate::render::{Depth, Footing, View};
use crate::wayland::ViewId;

#[derive(Debug, Clone, Copy)]
pub(crate) enum Frosting {
    Glass(Glass),
    Scrim { opacity: f32 },
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Behind {
    pub(crate) footing: Footing,
    pub(crate) density: f64,
    pub(crate) alpha: f32,
    pub(crate) stack: usize,
    pub(crate) view: Option<ViewId>,
    pub(crate) clip: Option<RoundedRect>,
}

impl Behind {
    fn place(&self, shape: RoundedRect) -> RoundedRect {
        self.footing.shape(shape)
    }
}

#[derive(Debug)]
struct PlacedPane {
    node: NodeId,
    pane: Pane,
    z: i32,
    turn: u64,
}

#[derive(Debug, Default)]
pub(crate) struct Panes {
    pane_shapes: FxHashMap<(SurfaceId, Option<ViewId>), PaneShapes>,
    viewed: FxHashSet<(SurfaceId, ViewId)>,
    shown: FxHashMap<u64, PlacedPane>,
    turn: u64,
    wanted: KeyedShapes,
    placed: Vec<(usize, Pane)>,
    repaint: Repaint<Painted>,
    holds: Vec<u64>,
    shapes: KeyedShapes,
    pieces: Vec<(u64, Piece)>,
    docked: Vec<RoundedRect>,
    ring: Option<Ring>,
}

impl Panes {
    pub(crate) fn begin(&mut self) {
        self.turn += 1;
        self.placed.clear();
        self.viewed.clear();
        self.ring = None;
    }

    pub(crate) fn enclose(
        &mut self,
        surfaces: &Surfaces,
        view: View,
        shift: f64,
        layers: impl Iterator<Item = (SurfaceId, Point<f64, Logical>)>,
    ) {
        self.docked.clear();
        for (root, origin) in layers {
            let (Some(region), Some(size)) = (
                blur_region(surfaces, root),
                surfaces.get(root).and_then(|surface| surface.size()),
            ) else {
                continue;
            };
            let footing = Footing::new(origin, view.scale);
            let shapes = self.pane_shapes.entry((root, None)).or_default();
            self.docked.extend(
                shapes
                    .panes(region, size)
                    .map(|(_, shape)| footing.shape(shape)),
            );
        }
        let shifted = rikka_types::Point::new((shift * view.scale) as f32, 0.0);
        self.ring = Ring::around(
            SceneRect::from(view.screen()).translate(shifted),
            &self.docked,
            Corner::Window.radius() * view.scale as f32,
        );
    }

    pub(crate) fn place(
        &mut self,
        scene: &mut Scene,
        surfaces: &Surfaces,
        root: SurfaceId,
        frosting: Frosting,
        behind: Behind,
        depth: &mut Depth,
    ) {
        let Some(surface) = surfaces.get(root) else {
            return;
        };
        let alpha = behind.alpha * surface.alpha() as f32;
        let (glass, behind) = match frosting {
            Frosting::Glass(glass) => (glass, Behind { alpha, ..behind }),
            Frosting::Scrim { opacity } => (
                Glass::scrim(),
                Behind {
                    alpha: alpha * opacity,
                    ..behind
                },
            ),
        };
        if !glass.draws() || behind.alpha <= 0.0 {
            return;
        }
        let Some(size) = surface.size() else {
            return;
        };
        let region = blur_region(surfaces, root);
        if region.is_none() && matches!(frosting, Frosting::Glass(_)) {
            return;
        }
        if let Some(view) = behind.view {
            self.viewed.insert((root, view));
        }
        let shapes = self.pane_shapes.entry((root, behind.view)).or_default();
        let mut wanted = std::mem::take(&mut self.wanted);
        wanted.clear();
        match region {
            Some(region) => wanted.extend(shapes.panes(region, size)),
            None => wanted.extend(shapes.held()),
        }
        self.frost(scene, &wanted, glass, behind, depth);
        self.wanted = wanted;
    }

    pub(crate) fn frost(
        &mut self,
        scene: &mut Scene,
        wanted: &[(u64, RoundedRect)],
        glass: Glass,
        behind: Behind,
        depth: &mut Depth,
    ) {
        if !glass.draws() || behind.alpha <= 0.0 {
            return;
        }
        let density = behind.density as f32;
        let material = Material {
            radius: glass.radius() * density,
            lens: glass.lens(density),
            frost: glass.frost(),
        };
        self.shapes.clear();
        self.shapes
            .extend(wanted.iter().filter_map(|&(key, shape)| {
                let placed = behind.place(shape);
                match behind.clip {
                    Some(clip) => placed.intersect(clip).map(|shape| (key, shape)),
                    None => Some((key, placed)),
                }
            }));
        self.pieces.clear();
        match (behind.view, behind.clip) {
            (Some(_), Some(_)) => self.pieces.extend(
                self.shapes
                    .iter()
                    .map(|&(key, shape)| (key, Piece::lone(shape))),
            ),
            _ => joints::pieces(&self.shapes, self.ring.as_ref(), &mut self.pieces),
        }
        for &(key, piece) in &self.pieces {
            let z = depth.next();
            let pane = match self.shown.get(&key) {
                Some(placed) if placed.pane.cut_like(piece, material) => {
                    placed.pane.faded(behind.alpha)
                }
                _ => Pane::new(key, piece, material, behind.alpha),
            };
            show(&mut self.shown, scene, pane, z, self.turn);
            self.placed.push((behind.stack, pane));
        }
    }

    pub(crate) fn finish(&mut self, scene: &mut Scene, surfaces: &Surfaces) {
        let turn = self.turn;
        self.shown.retain(|_, shown| {
            let stays = shown.turn == turn;
            if !stays {
                scene.remove(shown.node);
            }
            stays
        });
        let viewed = &self.viewed;
        self.pane_shapes.retain(|(surface, view), _| {
            surfaces.get(*surface).is_some()
                && view.is_none_or(|view| viewed.contains(&(*surface, view)))
        });
    }

    pub(crate) fn bands(&self) -> impl Iterator<Item = (usize, Rect<i32, Physical>)> + '_ {
        self.placed
            .iter()
            .map(|(stack, pane)| (*stack, pane.watched()))
    }

    pub(crate) fn placed(&self) -> &[(usize, Pane)] {
        &self.placed
    }

    pub(crate) fn refresh_backdrops(
        &mut self,
        scene: &mut Scene,
        painted: &[Occupant<'_, Painted>],
    ) {
        self.holds.clear();
        for stale in self.repaint.stale_regions(painted) {
            let Some(shown) = self.shown.get(&stale.key) else {
                continue;
            };
            let keep = match stale.stale.is_empty() {
                true => BackdropCache::current(stale.key),
                false => BackdropCache::stale(
                    stale.key,
                    stale.stale.iter().copied().map(SceneRect::from),
                ),
            };
            scene.edit(shown.node).backdrop_cache(keep);
            self.holds.push(stale.key);
        }
    }

    pub(crate) fn holds(&self) -> &[u64] {
        &self.holds
    }

    pub(crate) fn landed(&mut self) {
        self.repaint.landed();
    }
}

fn show(shown: &mut FxHashMap<u64, PlacedPane>, scene: &mut Scene, pane: Pane, z: i32, turn: u64) {
    match shown.get_mut(&pane.key) {
        Some(placed) => {
            let (was, now) = (placed.pane, pane.piece);
            let mut edit = scene.edit(placed.node);
            if was.piece.shape != now.shape {
                edit.rect(now.shape.rect).radii(now.shape.radii);
            }
            if was.piece.hollow != now.hollow {
                edit.cut_out(now.hollow);
            }
            if was.piece.body != now.body {
                edit.body(now.body);
            }
            if was.alpha != pane.alpha {
                edit.opacity(pane.alpha);
            }
            let (was_material, material) = (was.material, pane.material);
            if was_material.lens != material.lens {
                edit.lens(material.lens);
            }
            if was_material.radius != material.radius || was_material.frost != material.frost {
                edit.backdrop(material.blur());
            }
            if placed.z != z {
                edit.z(z);
            }
            drop(edit);
            placed.pane = pane;
            placed.z = z;
            placed.turn = turn;
        }
        None => {
            let piece = pane.piece;
            let mut node = Node::rounded_rect(piece.shape.rect, piece.shape.radii)
                .fill(Color::TRANSPARENT)
                .opacity(pane.alpha)
                .backdrop(pane.material.blur())
                .body(piece.body)
                .z(z);
            if let Some(lens) = pane.material.lens {
                node = node.lens(lens);
            }
            if let Some(hollow) = piece.hollow {
                node = node.cut_out(hollow);
            }
            let node = scene.insert(node);
            shown.insert(
                pane.key,
                PlacedPane {
                    node,
                    pane,
                    z,
                    turn,
                },
            );
        }
    }
}
