use std::collections::BTreeMap;
use std::fmt;
use std::time::{Duration, Instant};

use rikka_compositor_desktop::{Drawn, SnapshotId};
use rikka_compositor_geometry::{Logical, Physical, Rect};
use rikka_compositor_output::CaptureSessionId;
use rikka_compositor_planes::Surface as Candidate;
use rikka_compositor_reactor::Reactor;
use rikka_compositor_surface::{Dmabuf, Feedback, SurfaceId, Surfaces};
use rikka_compositor_types::OutputId;
use rikka_renderer::{Audience, Renderer, Scene, TextureId};
use rikka_types::{Color, Rect as SceneRect, RoundedRect};
use rustc_hash::{FxHashMap, FxHashSet};

use super::DragIcon;
use super::composition::Composition;
use super::holds::Pin;
use super::pointer::CursorFor;
use super::presenting::Presenting;
use super::staging::Staging;
use super::textures::ClientTextures;
use super::timeline::TimelineWatch;
use super::tree::SurfaceTree;
use super::view::View;
use crate::cursor::Cursor;
use crate::outputs::Output;
use crate::policy::Decor;
use crate::state::Compositor;

const BACKGROUND: Color = Color::rgba(0.06, 0.06, 0.08, 1.0);

const LOCKED_BACKGROUND: Color = Color::rgba(0.0, 0.0, 0.0, 1.0);

const MAX_RECYCLED: usize = 4;

pub(crate) struct Scenes {
    by_output: BTreeMap<OutputId, Composition>,
    by_capture: FxHashMap<CaptureSessionId, Composition>,
    textures: ClientTextures,
    drawn_textures: FxHashSet<TextureId>,
    shown_roots: FxHashSet<SurfaceId>,
    holders: Holders,
    reclaim_at: Option<Instant>,
    reactor: Reactor<Compositor>,
    drawn_at: FxHashMap<SurfaceId, Instant>,
    recycled: Vec<Vec<Drawn>>,
    spare_staging: Staging,
    watch: TimelineWatch,
    decor: Decor,
}

pub(crate) struct Stage<'a> {
    pub(crate) cursor: &'a mut Cursor,
    pub(crate) surfaces: &'a mut Surfaces,
    pub(crate) drawn: Vec<Drawn>,
    pub(crate) staging: Staging,
    pub(crate) icon: Option<DragIcon>,
    pub(crate) corners: bool,
    pub(crate) locked: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Composed {
    pub(crate) drawn: Vec<Drawn>,
    pub(crate) staging: Staging,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Framing {
    Screen { cursor: bool },
    Window { cursor: bool },
    Cursor,
}

impl Scenes {
    pub(crate) fn new(reactor: &Reactor<Compositor>, watch: TimelineWatch, decor: Decor) -> Self {
        Self {
            by_output: BTreeMap::new(),
            by_capture: FxHashMap::default(),
            textures: ClientTextures::default(),
            drawn_textures: FxHashSet::default(),
            shown_roots: FxHashSet::default(),
            holders: Holders::default(),
            reclaim_at: None,
            reactor: reactor.clone(),
            drawn_at: FxHashMap::default(),
            recycled: Vec::new(),
            spare_staging: Staging::default(),
            watch,
            decor,
        }
    }

    pub(crate) fn set_decor(&mut self, decor: Decor) -> bool {
        std::mem::replace(&mut self.decor, decor) != decor
    }

    pub(crate) fn compose(
        &mut self,
        output: &Output,
        stage: Stage<'_>,
        renderer: &mut Renderer,
    ) -> &mut Scene {
        self.textures.apply_colors(renderer);
        let decor = self.decor;
        let view = View::from_output(output);
        let composition = self
            .by_output
            .entry(output.id())
            .or_insert_with(Composition::new);
        composition.scene.set_background(backdrop(stage.locked));
        let composed = Composed {
            drawn: stage.drawn,
            staging: stage.staging,
        };
        composition.draw_trees(
            view,
            decor,
            stage.surfaces,
            &composed,
            &mut self.textures,
            renderer,
        );
        composition.draw_icon(
            view,
            stage.icon,
            stage.surfaces,
            &mut self.textures,
            renderer,
        );
        composition.draw_corners(output, stage.corners);
        composition.draw_cursor(
            view,
            stage.cursor,
            stage.surfaces,
            &mut self.textures,
            renderer,
            CursorFor::Screen {
                plane: output.has_cursor_plane(),
            },
        );
        let replaced = std::mem::replace(&mut composition.composed, composed);
        recycle(&mut self.recycled, replaced.drawn);
        self.spare_staging = replaced.staging;
        self.holders
            .redrawn(Holder::Output(output.id()), &mut self.textures);
        &mut composition.scene
    }

    pub(crate) fn compose_capture(
        &mut self,
        session: CaptureSessionId,
        view: Option<View>,
        framing: Framing,
        stage: Stage<'_>,
        renderer: &mut Renderer,
    ) -> &mut Scene {
        self.textures.apply_colors(renderer);
        let decor = self.decor;
        let composition = self
            .by_capture
            .entry(session)
            .or_insert_with(Composition::new);
        match framing {
            Framing::Screen { cursor } | Framing::Window { cursor } => {
                let icon = match framing {
                    Framing::Screen { .. } => stage.icon,
                    _ => None,
                };
                composition.scene.set_background(backdrop(stage.locked));
                let composed = Composed {
                    drawn: stage.drawn,
                    staging: stage.staging,
                };
                composition.draw_trees(
                    view,
                    decor,
                    stage.surfaces,
                    &composed,
                    &mut self.textures,
                    renderer,
                );
                composition.draw_icon(view, icon, stage.surfaces, &mut self.textures, renderer);
                match cursor {
                    true => composition.draw_cursor(
                        view,
                        stage.cursor,
                        stage.surfaces,
                        &mut self.textures,
                        renderer,
                        CursorFor::Capture,
                    ),
                    false => composition.hide_cursor(renderer),
                }
                recycle(&mut self.recycled, composed.drawn);
            }
            Framing::Cursor => {
                composition.scene.set_background(Color::TRANSPARENT);
                let image = stage.cursor.image(view.map_or(1.0, |view| view.scale));
                let at = SceneRect::new(0.0, 0.0, image.width as f32, image.height as f32);
                composition.place_pointer(image, at, true, Audience::Everyone, renderer);
            }
        }
        self.holders
            .redrawn(Holder::Capture(session), &mut self.textures);
        &mut composition.scene
    }

    pub(crate) fn reclaim(&mut self, surfaces: &mut Surfaces, renderer: &mut Renderer) {
        self.textures.orphan_destroyed(surfaces);
        let now = Instant::now();
        if self.textures.is_reclaim_due(now) {
            self.drawn_textures.clear();
            for composition in self.by_output.values().chain(self.by_capture.values()) {
                self.drawn_textures.extend(composition.textures());
            }
            self.textures.reclaim(&self.drawn_textures, renderer, now);
            self.holders
                .find(self.textures.held(), &self.by_output, &self.by_capture);
        }
        if let Some(expiry) = self.textures.next_expiry() {
            self.reclaim_by(expiry);
        }
    }

    fn reclaim_by(&mut self, expiry: Instant) {
        if self.reclaim_at.is_some_and(|armed| armed <= expiry) {
            return;
        }
        self.reclaim_at = Some(expiry);
        self.reactor
            .timer(expiry, move |compositor: &mut Compositor| {
                if compositor.scenes.reclaim_at == Some(expiry) {
                    compositor.scenes.reclaim_at = None;
                }
            });
    }

    pub(crate) fn spare_drawn(&mut self) -> Vec<Drawn> {
        self.recycled.pop().unwrap_or_default()
    }

    pub(crate) fn spare_staging(&mut self) -> Staging {
        let mut staging = std::mem::take(&mut self.spare_staging);
        staging.clear();
        staging
    }

    pub(crate) fn composed(&self, output: OutputId) -> Option<&Composed> {
        self.by_output
            .get(&output)
            .map(|composition| &composition.composed)
    }

    pub(crate) fn portrays_windows(&self, output: OutputId) -> bool {
        self.composed(output).is_some_and(|composed| {
            composed
                .staging
                .portrayed
                .values()
                .any(|portrayed| !portrayed.is_empty())
        })
    }

    pub(crate) fn scene(&mut self, output: OutputId) -> Option<&mut Scene> {
        self.by_output
            .get_mut(&output)
            .map(|composition| &mut composition.scene)
    }

    pub(crate) fn forget_capture(&mut self, session: CaptureSessionId, renderer: &mut Renderer) {
        if let Some(mut composition) = self.by_capture.remove(&session) {
            composition.hide_pointer(renderer);
            self.textures.unkeep(composition.staged.thaw_all());
            self.holders
                .redrawn(Holder::Capture(session), &mut self.textures);
        }
    }

    pub(crate) fn touch(
        &mut self,
        surface: SurfaceId,
        shown: bool,
        surfaces: &mut Surfaces,
        renderer: &mut Renderer,
    ) {
        match shown {
            true => self.textures.upload_early(surface, surfaces, renderer),
            false => self.textures.touch(surface),
        }
    }

    pub(crate) fn validate(&mut self, dmabuf: &Dmabuf, renderer: &mut Renderer) -> bool {
        self.textures.validate(dmabuf, renderer)
    }

    pub(crate) fn forget_surface(&mut self, surface: SurfaceId) {
        self.textures.forget(surface);
        self.drawn_at.remove(&surface);
        self.watch_kept_textures();
    }

    pub(crate) fn drawn(
        &mut self,
        output: OutputId,
        surfaces: &mut Surfaces,
        time: Duration,
        frame: u64,
        mut occluded: impl FnMut(SurfaceId),
    ) {
        let Some(composition) = self.by_output.get_mut(&output) else {
            return;
        };
        composition.landed();
        let now = Instant::now();
        for tree in composition.drawn_trees() {
            if !tree.is_shown() {
                occluded(tree.root());
                continue;
            }
            surfaces.frame_done_for(tree.members(), time);
            self.drawn_at.insert(tree.root(), now);
        }
        self.textures.read(composition.surfaces(), frame);
        self.watch_kept_textures();
    }

    pub(crate) fn capture_drawn(
        &mut self,
        session: CaptureSessionId,
        frame: u64,
        surfaces: &mut Surfaces,
        time: Duration,
    ) {
        if let Some(composition) = self.by_capture.get_mut(&session) {
            let now = Instant::now();
            self.shown_roots.clear();
            self.shown_roots
                .extend(self.by_output.values().flat_map(|shown| {
                    shown
                        .drawn_trees()
                        .filter(|tree| tree.is_shown())
                        .map(SurfaceTree::root)
                }));
            for tree in composition.drawn_trees() {
                let root = tree.root();
                if !self.shown_roots.contains(&root) {
                    surfaces.frame_done_for(tree.members(), time);
                    self.drawn_at.insert(root, now);
                }
            }
            composition.landed();
            self.textures.read(composition.surfaces(), frame);
        }
        self.watch_kept_textures();
    }

    pub(crate) fn output_captured(&mut self, output: OutputId, frame: u64) {
        if let Some(composition) = self.by_output.get(&output) {
            self.textures.read(composition.surfaces(), frame);
        }
        self.watch_kept_textures();
    }

    pub(crate) fn watch_frame(&mut self, frame: u64) {
        self.watch.ask(frame);
    }

    pub(crate) fn gpu_reached(&mut self, finished: u64, surfaces: &mut Surfaces) {
        self.textures.release(finished, surfaces);
        self.watch_kept_textures();
    }

    pub(crate) fn pin(&mut self, surface: SurfaceId) -> Option<Pin> {
        self.textures.pin(surface)
    }

    pub(crate) fn unpin(&mut self, pin: Pin, surfaces: &mut Surfaces) {
        self.textures.unpin(pin, surfaces);
        self.watch_kept_textures();
    }

    pub(crate) fn generation(&self, surface: SurfaceId) -> Option<u64> {
        self.textures
            .look(surface)
            .map(|(_, generation)| generation)
    }

    fn watch_kept_textures(&mut self) {
        if let Some(frame) = self.textures.awaited() {
            self.watch.ask(frame);
        }
    }

    pub(crate) fn feedback(
        &self,
        output: OutputId,
        surfaces: &mut Surfaces,
        scanned: Option<SurfaceId>,
    ) -> Presenting {
        let mut composited = Feedback::default();
        let mut zero_copy = Feedback::default();
        if let Some(composition) = self.by_output.get(&output) {
            for tree in composition.drawn_trees() {
                let members = tree.members();
                match scanned
                    .filter(|scanned| members.iter().any(|placed| placed.surface == *scanned))
                {
                    None => composited.absorb(surfaces.take_feedback_for(members)),
                    Some(scanned) => {
                        for placed in members {
                            let taken = surfaces.take_feedback_for(std::slice::from_ref(placed));
                            match placed.surface == scanned {
                                true => zero_copy.absorb(taken),
                                false => composited.absorb(taken),
                            }
                        }
                    }
                }
            }
        }
        Presenting::new(composited, zero_copy)
    }

    pub(crate) fn showing(&self, root: SurfaceId) -> impl Iterator<Item = OutputId> + '_ {
        self.by_output
            .iter()
            .filter(move |(_, composition)| composition.roots().any(|shown| shown == root))
            .map(|(output, _)| *output)
    }

    pub(crate) fn drawn_within(&self, root: SurfaceId, within: Duration) -> bool {
        self.drawn_at
            .get(&root)
            .is_some_and(|drawn| drawn.elapsed() < within)
    }

    pub(crate) fn covering(
        &self,
        output: OutputId,
        whole: Rect<i32, Physical>,
        surfaces: &Surfaces,
    ) -> Option<Candidate<SurfaceId>> {
        self.by_output
            .get(&output)?
            .covering(whole, surfaces, &self.textures)
    }

    pub(crate) fn damage_whole(&mut self, output: OutputId) {
        if let Some(composition) = self.by_output.get_mut(&output) {
            composition.scene.damage_all();
        }
    }

    pub(crate) fn forget(&mut self, output: OutputId, renderer: &mut Renderer) {
        if let Some(mut composition) = self.by_output.remove(&output) {
            composition.hide_pointer(renderer);
            self.textures.unkeep(composition.staged.thaw_all());
            self.holders
                .redrawn(Holder::Output(output), &mut self.textures);
        }
    }

    pub(crate) fn freeze(
        &mut self,
        root: SurfaceId,
        snapshot: SnapshotId,
        geometry: Rect<i32, Logical>,
        frosted: &[RoundedRect],
    ) -> bool {
        let mut frozen = false;
        for composition in self
            .by_output
            .values_mut()
            .chain(self.by_capture.values_mut())
        {
            let Some(tree) = composition
                .trees
                .iter()
                .find(|tree| tree.root() == root && tree.view().is_none())
            else {
                continue;
            };
            if let Some(looks) = composition.staged.freeze(tree, snapshot, geometry, frosted) {
                frozen = true;
                self.textures.keep(looks);
            }
        }
        frozen
    }

    pub(crate) fn thaw(&mut self, snapshot: SnapshotId) {
        for composition in self
            .by_output
            .values_mut()
            .chain(self.by_capture.values_mut())
        {
            let looks = composition.staged.thaw(snapshot);
            self.textures.unkeep(looks);
        }
    }
}

fn backdrop(locked: bool) -> Color {
    match locked {
        true => LOCKED_BACKGROUND,
        false => BACKGROUND,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Holder {
    Output(OutputId),
    Capture(CaptureSessionId),
}

#[derive(Debug, Default)]
struct Holders {
    holding: Vec<Holder>,
}

impl Holders {
    fn find(
        &mut self,
        held: &[TextureId],
        by_output: &BTreeMap<OutputId, Composition>,
        by_capture: &FxHashMap<CaptureSessionId, Composition>,
    ) {
        self.holding.clear();
        if held.is_empty() {
            return;
        }
        let draws_held = |composition: &Composition| {
            composition
                .textures()
                .any(|texture| held.contains(&texture))
        };
        self.holding.extend(
            by_output
                .iter()
                .filter(|(_, composition)| draws_held(composition))
                .map(|(output, _)| Holder::Output(*output)),
        );
        self.holding.extend(
            by_capture
                .iter()
                .filter(|(_, composition)| draws_held(composition))
                .map(|(session, _)| Holder::Capture(*session)),
        );
    }

    fn redrawn(&self, holder: Holder, textures: &mut ClientTextures) {
        if self.holding.contains(&holder) {
            textures.recheck();
        }
    }
}

fn recycle(recycled: &mut Vec<Vec<Drawn>>, mut drawn: Vec<Drawn>) {
    if recycled.len() < MAX_RECYCLED {
        drawn.clear();
        recycled.push(drawn);
    }
}

impl fmt::Debug for Scenes {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Scenes")
            .field("outputs", &self.by_output.keys().collect::<Vec<_>>())
            .field("captures", &self.by_capture.len())
            .field("textures", &self.textures)
            .field("decor", &self.decor)
            .finish()
    }
}
