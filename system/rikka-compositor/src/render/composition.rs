use rikka_compositor_desktop::{Drawn, Target, WindowId};
use rikka_compositor_geometry::{Direction, Logical, Physical, Point, Rect, Region, Size};
use rikka_compositor_output::shadow_region;
use rikka_compositor_planes::Surface as Candidate;
use rikka_compositor_surface::{SurfaceId, Surfaces};
use rikka_renderer::{Renderer, Scene, TextureId};
use rikka_theme::Corner;
use rikka_types::RoundedRect;

use super::DragIcon;
use super::caption::PlacedCaption;
use super::corners::Corners;
use super::depth::Depth;
use super::edge::Edge;
use super::footing::Footing;
use super::marks::EdgeMarks;
use super::pointer::{CURSOR_Z, Pointer};
use super::scenes::Composed;
use super::shadow::Shading;
use super::staged::Staged;
use super::staging::{Frosted, Leaving, Portrayed, Staging};
use super::textures::ClientTextures;
use super::tree::{Drawn as DrawnSurface, Placement, SurfaceTree};
use super::view::View;
use super::window_shape::Shaped;
use crate::glass::{Behind, Frosting, Occupant, Painted, Pane, Panes, hide};
use crate::outputs::Output;
use crate::policy::{Decor, Glass};
use crate::wayland::ViewId;

const ICON_Z: i32 = CURSOR_Z - 512;

const ROUNDED_OVER: i32 = 2;

#[derive(Debug, Clone, Copy)]
struct BackdropExtra {
    tree: usize,
    pane: usize,
    surface: Painted,
    rect: Rect<i32, Physical>,
    alpha: f32,
    clip: Option<RoundedRect>,
}

pub(super) struct Composition {
    pub(super) scene: Scene,
    pub(super) trees: Vec<SurfaceTree>,
    pub(super) icon: Option<SurfaceTree>,
    pub(super) cursor: Option<SurfaceTree>,
    pub(super) corners: Option<Corners>,
    pub(super) pointer: Option<Pointer>,
    pub(super) panes: Panes,
    outlines: EdgeMarks<WindowId>,
    preselections: EdgeMarks<(WindowId, Direction)>,
    bands: Vec<(usize, Rect<i32, Physical>)>,
    moving: Vec<usize>,
    spare: Vec<SurfaceTree>,
    extras: Vec<BackdropExtra>,
    placed_panes: Vec<(usize, Pane)>,
    occupants: Vec<Occupant<'static, Painted>>,
    lifted: Vec<Drawn>,
    pub(super) staged: Staged,
    pub(super) composed: Composed,
    pub(super) covered: Region<Physical>,
    hiding: Region<Physical>,
}

struct Brush<'a> {
    view: View,
    decor: Decor,
    surfaces: &'a mut Surfaces,
    staging: &'a Staging,
    textures: &'a mut ClientTextures,
    renderer: &'a mut Renderer,
}

struct Chrome {
    shaped: Option<Shaped>,
    caption: Option<PlacedCaption>,
    casting: Casting,
}

#[derive(Debug, Clone, Copy)]
enum Casting {
    Nothing,
    Window { focus: f32 },
    Declared,
}

impl Casting {
    fn focus(self) -> f32 {
        match self {
            Casting::Window { focus } => focus,
            Casting::Nothing | Casting::Declared => 1.0,
        }
    }
}

impl Composition {
    pub(super) fn new() -> Self {
        Self {
            scene: Scene::new(),
            trees: Vec::new(),
            icon: None,
            cursor: None,
            corners: None,
            pointer: None,
            panes: Panes::default(),
            outlines: EdgeMarks::default(),
            preselections: EdgeMarks::default(),
            bands: Vec::new(),
            moving: Vec::new(),
            spare: Vec::new(),
            extras: Vec::new(),
            placed_panes: Vec::new(),
            occupants: Vec::new(),
            lifted: Vec::new(),
            staged: Staged::default(),
            composed: Composed::default(),
            covered: Region::new(),
            hiding: Region::new(),
        }
    }

    pub(super) fn landed(&mut self) {
        if !self.scene.has_damage() {
            self.panes.landed();
        }
    }

    fn drawn_trees_iter(&self) -> impl Iterator<Item = &SurfaceTree> + '_ {
        self.trees.iter().chain(&self.icon).chain(&self.cursor)
    }

    pub(super) fn roots(&self) -> impl Iterator<Item = SurfaceId> + '_ {
        self.drawn_trees().map(SurfaceTree::root)
    }

    pub(super) fn drawn_trees(&self) -> impl Iterator<Item = &SurfaceTree> + '_ {
        self.drawn_trees_iter()
            .filter(|tree| !tree.drawn().is_empty())
    }

    pub(super) fn textures(&self) -> impl Iterator<Item = TextureId> + '_ {
        self.drawn_trees_iter()
            .flat_map(|tree| tree.drawn().iter().filter_map(DrawnSurface::texture))
            .chain(self.staged.textures())
    }

    pub(super) fn surfaces(&self) -> impl Iterator<Item = SurfaceId> + '_ {
        self.drawn_trees_iter()
            .flat_map(|tree| tree.drawn().iter().map(|drawn| drawn.surface))
    }

    pub(super) fn draw_trees(
        &mut self,
        view: Option<View>,
        decor: Decor,
        surfaces: &mut Surfaces,
        composed: &Composed,
        textures: &mut ClientTextures,
        renderer: &mut Renderer,
    ) {
        let staging = &composed.staging;
        let mut previous_trees =
            std::mem::replace(&mut self.trees, std::mem::take(&mut self.spare));
        previous_trees.reverse();
        self.moving.clear();
        self.extras.clear();
        self.panes.begin();
        self.outlines.begin();
        self.preselections.begin();
        if let Some(view) = view {
            self.staged.mark_seen(view);
            let layers = composed.drawn.iter().filter_map(|item| {
                let Drawn::Surface {
                    target: target @ Target::Layer(_),
                    root,
                    location,
                } = *item
                else {
                    return None;
                };
                if staging.hidden.contains(&target) {
                    return None;
                }
                match staging.moved.get(&target) {
                    None => Some((root, (location - view.area.loc).to_f64())),
                    Some(moved) if moved.is_only_shifted() => {
                        let placement = moved.placement(location, view.area.loc, view.scale);
                        Some((root, placement.footing.origin))
                    }
                    Some(_) => None,
                }
            });
            if decor.glass.draws() {
                self.panes
                    .enclose(surfaces, view, staging.bars_shift, layers);
            }
            let mut brush = Brush {
                view,
                decor,
                surfaces: &mut *surfaces,
                staging,
                textures,
                renderer: &mut *renderer,
            };
            let mut depth = Depth::above(0);
            let mut lifted = std::mem::take(&mut self.lifted);
            lifted.clear();
            for item in &composed.drawn {
                match *item {
                    Drawn::Surface { target, .. } if staging.hidden.contains(&target) => {}
                    Drawn::Surface { target, .. } if staging.lifted.contains(&target) => {
                        lifted.push(*item);
                    }
                    Drawn::Surface {
                        target,
                        root,
                        location,
                    } => self.draw_surface(
                        &mut brush,
                        &mut previous_trees,
                        target,
                        root,
                        location,
                        &mut depth,
                    ),
                    Drawn::Snapshot {
                        snapshot, geometry, ..
                    } => {
                        if let Some(shown) = staging.exiting.get(&snapshot).copied() {
                            let exiting = Leaving {
                                snapshot,
                                geometry,
                                shown,
                            };
                            self.draw_frozen(decor, staging.shading, &exiting, view, &mut depth);
                        }
                    }
                }
            }
            for leaving in &staging.leaving {
                self.draw_frozen(decor, staging.shading, leaving, view, &mut depth);
            }
            if let Some(frosted) = &staging.frosted {
                self.frost_over(frosted, view, &mut depth);
            }
            self.staged.draw_into(&mut self.scene, staging, &mut depth);
            let (tree, pane) = (self.trees.len(), self.panes.placed().len());
            for (index, rect, alpha) in self.staged.over_drawn() {
                self.extras.push(BackdropExtra {
                    tree,
                    pane,
                    surface: Painted::PanelOver(index),
                    rect,
                    alpha,
                    clip: None,
                });
            }
            for &item in &lifted {
                if let Drawn::Surface {
                    target,
                    root,
                    location,
                } = item
                {
                    self.draw_surface(
                        &mut brush,
                        &mut previous_trees,
                        target,
                        root,
                        location,
                        &mut depth,
                    );
                }
            }
            self.lifted = lifted;
        }
        self.staged.finish(&mut self.scene, staging);
        self.outlines.finish(&mut self.scene);
        self.preselections.finish(&mut self.scene);
        for mut gone in previous_trees.drain(..) {
            gone.clear(&mut self.scene);
        }
        self.spare = previous_trees;
        self.panes.finish(&mut self.scene, surfaces);
        self.bands.clear();
        self.bands.extend(self.panes.bands());
        let bands = std::mem::take(&mut self.bands);
        self.occlude(&bands, view.map(View::screen));
        self.bands = bands;
        self.update_glass();
        renderer.retain_backdrops(self.panes.holds());
    }

    fn draw_surface(
        &mut self,
        brush: &mut Brush<'_>,
        previous_trees: &mut Vec<SurfaceTree>,
        target: Target,
        root: SurfaceId,
        location: Point<i32, Logical>,
        depth: &mut Depth,
    ) {
        let view = brush.view;
        let moved = brush.staging.moved.get(&target).copied();
        let caption = match target {
            Target::Window(window) => brush.staging.captions.get(&window).cloned(),
            Target::Layer(_) | Target::Popup(_) | Target::Lock(_) => None,
        };
        let casting = match target {
            Target::Window(window) => Casting::Window {
                focus: brush.staging.focus.get(&window).copied().unwrap_or(0.0),
            },
            Target::Layer(_) | Target::Popup(_) => Casting::Declared,
            Target::Lock(_) => Casting::Nothing,
        };
        let reach = brush.staging.shading.map_or(0, |shading| shading.reach());
        let bounds = brush
            .surfaces
            .bounding_box(root)
            .map(|mut bounds| {
                bounds.loc += location;
                bounds
            })
            .map(|bounds| {
                caption
                    .as_ref()
                    .map_or(bounds, |caption| bounds.merge(caption.geometry))
            });
        if moved.is_none() && !bounds.is_some_and(|bounds| bounds.grown(reach).overlaps(view.area))
        {
            return;
        }
        let mut tree = take_tree(previous_trees, root, None);
        tree.refresh(brush.surfaces, brush.textures, brush.renderer);
        if let Target::Window(window) = target
            && self
                .staged
                .beneath(&mut self.scene, brush.staging, window, depth)
        {
            let (tree, pane) = (self.trees.len(), self.panes.placed().len());
            for (index, rect, alpha) in self.staged.beneath_drawn() {
                self.extras.push(BackdropExtra {
                    tree,
                    pane,
                    surface: Painted::PanelBeneath(index),
                    rect,
                    alpha,
                    clip: None,
                });
            }
        }
        if moved.is_some() {
            self.moving.push(self.trees.len());
        }
        let shape = match target {
            Target::Window(window) => brush.staging.shapes.get(&window),
            Target::Layer(_) | Target::Popup(_) | Target::Lock(_) => None,
        };
        let drift = brush.staging.drift_of(target);
        tree.set_drift(drift);
        let mut placement = match moved {
            Some(moved) => {
                let moved = moved.drifted(drift);
                moved.placement(location, view.area.loc, view.scale)
            }
            None => {
                let origin = (location - view.area.loc).to_f64() + drift;
                let corner = shape.map_or(location, |shape| shape.geometry.loc) - location;
                Placement {
                    footing: Footing::new(origin, view.scale).cornered(corner.to_f64()),
                    alpha: 1.0,
                    clip: None,
                }
            }
        };
        let shaped = shape.map(|shape| shape.place(&placement, location));
        placement.clip = shaped.and_then(|shaped| shaped.clip());
        let frosting = match brush.staging.scrims.get(&target) {
            Some(&opacity) => Frosting::Scrim { opacity },
            None => Frosting::Glass(brush.decor.glass),
        };
        let caption = caption.map(|caption| caption.place(location, &placement));
        let chrome = Chrome {
            shaped,
            caption,
            casting,
        };
        self.draw_tree(brush, tree, placement, frosting, chrome, depth);
        self.draw_portrayed(brush, previous_trees, root, depth);
        let Some(shaped) = shaped else {
            return;
        };
        for outline in &brush.staging.outlines {
            if Target::Window(outline.window) == target {
                let edge = outline.edge(shaped.area, placement.alpha, view);
                let shown = self
                    .outlines
                    .show(&mut self.scene, outline.window, edge, depth);
                self.backdrop_mark(shown, Painted::Outline(outline.window));
            }
        }
        for preselected in &brush.staging.preselections {
            if Target::Window(preselected.window) == target {
                let edge = preselected.edge(shaped.area, placement.alpha, view);
                let shown =
                    self.preselections
                        .show(&mut self.scene, preselected.key(), edge, depth);
                let (window, direction) = preselected.key();
                self.backdrop_mark(shown, Painted::Preselection(window, direction));
            }
        }
    }

    fn backdrop_mark(&mut self, shown: Option<(Rect<i32, Physical>, f32)>, surface: Painted) {
        if let Some((rect, alpha)) = shown {
            self.extras.push(BackdropExtra {
                tree: self.trees.len(),
                pane: self.panes.placed().len(),
                surface,
                rect,
                alpha,
                clip: None,
            });
        }
    }

    fn draw_portrayed(
        &mut self,
        brush: &mut Brush<'_>,
        previous_trees: &mut Vec<SurfaceTree>,
        parent: SurfaceId,
        depth: &mut Depth,
    ) {
        let Some(portrayed) = brush.staging.portrayed.get(&parent) else {
            return;
        };
        let view = brush.view;
        for seen in portrayed {
            let placement = seen
                .moved
                .placement(seen.drawn_at, view.area.loc, view.scale);
            let shaped = seen
                .shape
                .map(|shape| shape.place(&placement, seen.drawn_at));
            let Some(clip) = portrayed_clip(seen, placement.footing, shaped, view) else {
                continue;
            };
            let placement = Placement {
                clip: Some(clip),
                ..placement
            };
            let mut tree = take_tree(previous_trees, seen.root, Some(seen.view));
            tree.refresh(brush.surfaces, brush.textures, brush.renderer);
            let frosting = Frosting::Glass(brush.decor.glass);
            let caption = seen
                .caption
                .clone()
                .map(|caption| caption.place(seen.drawn_at, &placement));
            let chrome = Chrome {
                shaped,
                caption,
                casting: Casting::Nothing,
            };
            self.draw_tree(brush, tree, placement, frosting, chrome, depth);
        }
    }

    fn draw_tree(
        &mut self,
        brush: &mut Brush<'_>,
        mut tree: SurfaceTree,
        placement: Placement,
        frosting: Frosting,
        Chrome {
            shaped,
            caption,
            casting,
        }: Chrome,
        depth: &mut Depth,
    ) {
        let view = tree.view();
        let surface_alpha = brush
            .surfaces
            .get(tree.root())
            .map_or(1.0, |surface| surface.alpha() as f32);
        let shading = brush.staging.shading.filter(|_| view.is_none());
        cast_shadows(
            &mut self.scene,
            brush,
            &mut tree,
            Shadowing {
                shading,
                casting,
                shaped,
                placement: &placement,
                alpha: surface_alpha * placement.alpha,
            },
            depth,
        );
        let behind = Behind {
            footing: placement.footing,
            density: brush.view.scale,
            alpha: placement.alpha,
            stack: self.trees.len(),
            view,
            clip: placement.clip,
        };
        self.panes.place(
            &mut self.scene,
            brush.surfaces,
            tree.root(),
            frosting,
            behind,
            depth,
        );
        let caption = caption.map(|caption| caption.with_alpha(surface_alpha));
        if let Some(caption) = caption
            .as_ref()
            .filter(|caption| caption.paint().translucent())
            && let Frosting::Glass(glass) = frosting
        {
            let band = (tree.caption_key(), caption.band());
            self.panes.frost(
                &mut self.scene,
                &[band],
                glass,
                Behind {
                    alpha: placement.alpha * surface_alpha,
                    ..behind
                },
                depth,
            );
        }
        tree.draw_caption(&mut self.scene, caption, depth);
        tree.draw(
            &mut self.scene,
            brush.surfaces,
            brush.textures,
            placement,
            depth,
        );
        let alpha = surface_alpha * placement.alpha;
        let edge = shaped
            .and_then(|shaped| shaped.edge(brush.decor.edge, alpha, brush.view))
            .map(|edge| Edge {
                clip: view.and(placement.clip),
                ..edge
            });
        tree.draw_edge(
            &mut self.scene,
            shaped.map(|shaped| shaped.shape),
            edge,
            depth,
        );
        self.trees.push(tree);
    }

    fn draw_frozen(
        &mut self,
        decor: Decor,
        shading: Option<Shading>,
        leaving: &Leaving,
        view: View,
        depth: &mut Depth,
    ) {
        self.staged
            .shade_leaving(&mut self.scene, leaving, view, shading, depth);
        let (tree, pane) = (self.trees.len(), self.panes.placed().len());
        for (index, rect, alpha) in self.staged.frozen_shadow_for(leaving.snapshot) {
            self.extras.push(BackdropExtra {
                tree,
                pane,
                surface: Painted::FrozenShadow(leaving.snapshot, index),
                rect,
                alpha,
                clip: None,
            });
        }
        self.frost_frozen(decor.glass, leaving, view, depth);
        self.staged
            .leaving(&mut self.scene, leaving, view, decor.edge, depth);
        let (tree, pane) = (self.trees.len(), self.panes.placed().len());
        for (index, rect, alpha, clip) in self.staged.frozen_drawn_for(leaving.snapshot) {
            self.extras.push(BackdropExtra {
                tree,
                pane,
                surface: Painted::Frozen(leaving.snapshot, index),
                rect,
                alpha,
                clip,
            });
        }
    }

    fn frost_frozen(&mut self, glass: Glass, leaving: &Leaving, view: View, depth: &mut Depth) {
        let Some((panes, footing)) = self.staged.panes(leaving, view) else {
            return;
        };
        let behind = Behind {
            footing,
            density: view.scale,
            alpha: leaving.shown.alpha,
            stack: self.trees.len(),
            view: None,
            clip: None,
        };
        self.panes
            .frost(&mut self.scene, panes, glass, behind, depth);
    }

    fn frost_over(&mut self, frosted: &Frosted, view: View, depth: &mut Depth) {
        let behind = Behind {
            footing: view.footing(),
            density: view.scale,
            alpha: frosted.alpha,
            stack: self.trees.len(),
            view: None,
            clip: None,
        };
        self.panes.frost(
            &mut self.scene,
            &frosted.panes,
            Glass::scrim(),
            behind,
            depth,
        );
    }

    fn update_glass(&mut self) {
        if self.panes.placed().is_empty() {
            self.panes.refresh_backdrops(&mut self.scene, &[]);
            return;
        }
        let mut placed = std::mem::take(&mut self.placed_panes);
        placed.clear();
        placed.extend_from_slice(self.panes.placed());
        let mut painted = recycled(std::mem::take(&mut self.occupants));
        let mut pane_cursor = 0;
        let mut extra_cursor = 0;
        for stack in 0..=self.trees.len() {
            while extra_cursor < self.extras.len() && self.extras[extra_cursor].tree == stack {
                let extra = self.extras[extra_cursor];
                while pane_cursor < extra.pane && pane_cursor < placed.len() {
                    painted.push(Occupant::Pane(&placed[pane_cursor].1));
                    pane_cursor += 1;
                }
                painted.push(Occupant::Surface {
                    surface: extra.surface,
                    rect: extra.rect,
                    alpha: extra.alpha,
                    clip: extra.clip,
                    changed: &[],
                });
                extra_cursor += 1;
            }
            if let Some(tree) = self.trees.get(stack) {
                let view = tree.view();
                painted.extend(tree.shadows().drawn().map(|shown| Occupant::Surface {
                    surface: Painted::Shadow(tree.root(), view, shown.index),
                    rect: shown.bounds,
                    alpha: shown.alpha,
                    clip: None,
                    changed: shown.changed,
                }));
                while pane_cursor < placed.len() && placed[pane_cursor].0 == stack {
                    painted.push(Occupant::Pane(&placed[pane_cursor].1));
                    pane_cursor += 1;
                }
                if let Some(caption) = tree.caption() {
                    painted.push(Occupant::Surface {
                        surface: Painted::Caption(tree.root(), view),
                        rect: caption.area(),
                        alpha: caption.alpha(),
                        clip: None,
                        changed: tree.caption_changed(),
                    });
                }
                painted.extend(tree.drawn().iter().map(|drawn| Occupant::Surface {
                    surface: Painted::Surface(drawn.surface, view),
                    rect: drawn.rect,
                    alpha: drawn.opacity(),
                    clip: drawn.clip(),
                    changed: &drawn.changed,
                }));
                if let Some((rect, alpha, clip)) = tree.edge_bounds() {
                    painted.push(Occupant::Surface {
                        surface: Painted::Edge(tree.root(), view),
                        rect,
                        alpha,
                        clip,
                        changed: &[],
                    });
                }
            } else {
                while pane_cursor < placed.len() {
                    painted.push(Occupant::Pane(&placed[pane_cursor].1));
                    pane_cursor += 1;
                }
            }
        }
        self.panes.refresh_backdrops(&mut self.scene, &painted);
        self.occupants = recycled(painted);
        self.placed_panes = placed;
    }

    fn occlude(
        &mut self,
        bands: &[(usize, Rect<i32, Physical>)],
        screen: Option<Rect<i32, Physical>>,
    ) {
        let (covered, hiding) = (&mut self.covered, &mut self.hiding);
        covered.clear();
        for (stack, tree) in self.trees.iter_mut().enumerate().rev() {
            for index in (0..tree.drawn().len()).rev() {
                let drawn = &tree.drawn()[index];
                let outside = screen.is_some_and(|screen| !drawn.rect.overlaps(screen));
                let hidden = !drawn.rect.is_empty() && (outside || covered.covers(drawn.rect));
                hide(covered, hiding, &drawn.opaque, stack, bands);
                tree.show(&mut self.scene, index, !hidden);
            }
        }
    }

    pub(super) fn covering(
        &self,
        whole: Rect<i32, Physical>,
        surfaces: &Surfaces,
        textures: &ClientTextures,
    ) -> Option<Candidate<SurfaceId>> {
        if !self.scene.effects().is_empty() {
            return None;
        }
        self.trees
            .iter()
            .enumerate()
            .rev()
            .filter(|(stack, tree)| tree.view().is_none() && !self.moving.contains(stack))
            .flat_map(|(stack, tree)| tree.drawn().iter().rev().map(move |drawn| (stack, drawn)))
            .filter(|(_, drawn)| drawn.shown() && drawn.rect.contains_rect(whole))
            .find_map(|(stack, drawn)| self.candidate(whole, stack, drawn, surfaces, textures))
    }

    fn candidate(
        &self,
        whole: Rect<i32, Physical>,
        stack: usize,
        drawn: &DrawnSurface,
        surfaces: &Surfaces,
        textures: &ClientTextures,
    ) -> Option<Candidate<SurfaceId>> {
        if !drawn.unclipped() || drawn.opacity() < 1.0 {
            return None;
        }
        let opaque = {
            let mut region = Region::new();
            drawn.opaque.iter().for_each(|rect| region.add(*rect));
            region.covers(drawn.rect)
        };
        let format = textures.scanout_format(drawn.surface)?;
        let surface = surfaces.get(drawn.surface)?;
        let buffer = surface.buffer_size()?;
        let transform = surface.transform();
        let unstretched = surface.sized_in_pixels()
            && drawn.rect.loc == whole.loc
            && Size::<i32, Physical>::new(buffer.w, buffer.h).transformed(transform) == whole.size
            && drawn.rect.size.w - whole.size.w <= ROUNDED_OVER
            && drawn.rect.size.h - whole.size.h <= ROUNDED_OVER;
        Some(Candidate {
            id: drawn.surface,
            format,
            buffer,
            source: surface
                .source_in_buffer()
                .unwrap_or_else(|| Rect::from_size(buffer).to_f64()),
            transform,
            placement: if unstretched { whole } else { drawn.rect },
            opaque,
            covered: self.covered(stack, drawn),
            tearing: surface.tearing(),
        })
    }

    fn covered(&self, stack: usize, drawn: &DrawnSurface) -> bool {
        self.bands
            .iter()
            .any(|(above, band)| *above > stack && band.intersection(drawn.rect).is_some())
            || self
                .scene
                .painted_over(drawn.node(), drawn.rect.into())
                .is_some()
    }

    pub(super) fn draw_icon(
        &mut self,
        view: Option<View>,
        icon: Option<DragIcon>,
        surfaces: &mut Surfaces,
        textures: &mut ClientTextures,
        renderer: &mut Renderer,
    ) {
        let Some((view, icon)) = view.zip(icon) else {
            if let Some(mut tree) = self.icon.take() {
                tree.clear(&mut self.scene);
            }
            return;
        };
        let mut tree = match self.icon.take() {
            Some(tree) if tree.root() == icon.surface => tree,
            Some(mut other) => {
                other.clear(&mut self.scene);
                SurfaceTree::new(icon.surface)
            }
            None => SurfaceTree::new(icon.surface),
        };
        tree.refresh(surfaces, textures, renderer);
        let mut depth = Depth::above(ICON_Z);
        tree.draw(
            &mut self.scene,
            surfaces,
            textures,
            Placement {
                footing: Footing::new(icon.at - view.area.loc.to_f64(), view.scale),
                alpha: 1.0,
                clip: None,
            },
            &mut depth,
        );
        self.icon = Some(tree);
    }

    pub(super) fn draw_corners(&mut self, output: &Output, presence: f32) {
        let previous_corners = self.corners.take();
        self.corners = match output.physical_size() {
            Some(size) => Corners::show(
                previous_corners,
                &mut self.scene,
                (size.w, size.h),
                Corner::Window.radius() * output.scale().factor() as f32 * presence,
                CURSOR_Z - 1,
            ),
            None => {
                Corners::hide(previous_corners, &mut self.scene);
                None
            }
        };
    }
}

struct Shadowing<'a> {
    shading: Option<Shading>,
    casting: Casting,
    shaped: Option<Shaped>,
    placement: &'a Placement,
    alpha: f32,
}

fn cast_shadows(
    scene: &mut Scene,
    brush: &Brush<'_>,
    tree: &mut SurfaceTree,
    shadowing: Shadowing<'_>,
    depth: &mut Depth,
) {
    let Shadowing {
        shading,
        casting,
        shaped,
        placement,
        alpha,
    } = shadowing;
    let focus = casting.focus();
    let surfaces: &Surfaces = &*brush.surfaces;
    let root = tree.root();
    tree.draw_shadows(scene, focus, depth, |casts, declared| {
        let Some(shading) = shading else {
            return;
        };
        match casting {
            Casting::Nothing => {}
            Casting::Window { .. } => {
                casts.extend(shaped.and_then(|shaped| shaped.cast(&shading, focus, alpha)));
            }
            Casting::Declared => {
                let Some(size) = surfaces.get(root).and_then(|surface| surface.size()) else {
                    return;
                };
                let zoom = placement.footing.zoom();
                let shapes = declared.read(shadow_region(surfaces, root), size);
                casts.extend(shapes.iter().filter_map(|shape| {
                    let body = placement.footing.shape(*shape);
                    shading.cast(body, zoom, focus, alpha)
                }));
            }
        }
    });
}

fn recycled<'a, 'b>(spare: Vec<Occupant<'a, Painted>>) -> Vec<Occupant<'b, Painted>> {
    spare.into_iter().flat_map(|_| None).collect()
}

fn take_tree(trees: &mut Vec<SurfaceTree>, root: SurfaceId, view: Option<ViewId>) -> SurfaceTree {
    match trees
        .iter()
        .rposition(|tree| tree.root() == root && tree.view() == view)
    {
        Some(index) => trees.remove(index),
        None => SurfaceTree::through_view(root, view),
    }
}

fn portrayed_clip(
    seen: &Portrayed,
    footing: Footing,
    shaped: Option<Shaped>,
    view: View,
) -> Option<RoundedRect> {
    let Rect { loc, size } = seen.moved.geometry;
    let whole = Rect::new(loc - seen.drawn_at, size).to_f64();
    let crop = RoundedRect::rect(footing.pixels(whole).into());
    let crop = match shaped.and_then(|shaped| shaped.clip()) {
        Some(area) => crop.intersect(area)?,
        None => crop,
    };
    match seen.clip {
        Some(clip) => crop.intersect(view.footing().shape(clip)),
        None => Some(crop),
    }
}
