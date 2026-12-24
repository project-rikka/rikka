use std::sync::Arc;

use glam::Vec2;
use modeler_view::{Backdrop, Bench, Piece, Shade, Stage, Staged, Workpiece};
use rikka_model::Bounds;
use rikka_renderer::Renderer;
use rikka_renderer_3d::{Camera, EditorGrid, Frame, GridColors, GridPlane};
use rikka_spatial::{ClipSpace, NdcDepth, NdcY, View, Viewport};
use rikka_sync::Mutex;
use rikka_types::{Key, KeyLocation, Modifiers, PixelSize};
use rikka_viewport::{SceneCtx, ViewportScene};

use crate::easel::{Seen, Travel};
use crate::orbit::{Look, Orbit};

const GRID: GridColors = GridColors {
    line: [128, 128, 136, 70],
    emphasis: [140, 140, 150, 120],
    axes: [[214, 76, 88, 200], [104, 190, 84, 200], [82, 128, 232, 200]],
};
const STEPS: [f32; 8] = [0.01, 0.1, 1.0, 10.0, 100.0, 1000.0, 10_000.0, 100_000.0];
const REACH: f32 = 200.0;
const TURN_PER_KEY: f32 = 24.0;

pub(crate) type SharedScene = Arc<Mutex<Scene>>;

/// Draws a scene. What lies on the GPU is held here alone, so that nobody who looks around waits
/// for an upload.
pub(crate) struct Drawn {
    scene: SharedScene,
    stage: Option<Stage>,
    bench: Option<Bench>,
    is_edited: bool,
}

pub(crate) struct Draft {
    staged: Option<Staged>,
    piece: Option<Option<Workpiece>>,
    dress: Option<Option<Arc<Backdrop>>>,
    shade: Shade,
    pieces: Vec<Arc<Piece>>,
    camera: Camera,
    distance: f32,
}

#[derive(Default)]
pub(crate) struct Scene {
    wanted: Option<Staged>,
    piece: Option<Option<Workpiece>>,
    dress: Option<Option<Arc<Backdrop>>>,
    shade: Shade,
    pieces: Vec<Arc<Piece>>,
    orbit: Orbit,
    centered: Orbit,
    size: PixelSize,
    is_stale: bool,
}

impl ViewportScene for Drawn {
    type Draft = Draft;

    fn build(&mut self, ctx: SceneCtx<'_>) -> Option<Draft> {
        self.scene.lock().draft(ctx)
    }

    fn record(&mut self, draft: Draft, renderer: &mut Renderer) -> Option<Frame> {
        if let Some(staged) = draft.staged {
            match Stage::upload(renderer, staged) {
                Ok(stage) => {
                    if let Some(before) = self.stage.replace(stage) {
                        before.strike(renderer);
                    }
                }
                Err(error) => tracing::error!(%error, "failed to upload the model"),
            }
        }
        if let Some(piece) = &draft.piece {
            self.is_edited = piece.is_some();
        }
        if draft.piece.is_some() || draft.dress.is_some() || self.bench.is_some() {
            let piece = draft.piece.map(Option::unwrap_or_default);
            let changed = self.bench(renderer).and_then(|bench| {
                bench.shade(renderer, draft.shade)?;
                if let Some(dress) = draft.dress {
                    bench.dress(renderer, dress.as_deref())?;
                }
                for piece in &draft.pieces {
                    bench.redraw(renderer, piece)?;
                }
                piece.map_or(Ok(()), |piece| bench.lay(renderer, piece))
            });
            if let Err(error) = changed {
                tracing::error!(%error, "failed to show the edited mesh");
            }
        }
        let mut frame = self.stage.as_ref()?.frame(draft.camera);
        frame.editor_grid(EditorGrid {
            plane: GridPlane::Floor,
            show_plane: true,
            axes: [true, false, true],
            aligned: false,
            steps: STEPS,
            distance: draft.distance,
            clip_end: REACH,
            line_width: 1.0,
            colors: GRID,
        });
        if let Some(bench) = self.bench.as_ref().filter(|_| self.is_edited) {
            bench.draw(&mut frame);
        }
        Some(frame)
    }
}

impl Drawn {
    pub(crate) fn new(scene: SharedScene) -> Drawn {
        Drawn {
            scene,
            stage: None,
            bench: None,
            is_edited: false,
        }
    }

    fn bench(&mut self, renderer: &mut Renderer) -> Result<&mut Bench, String> {
        Ok(match &mut self.bench {
            Some(bench) => bench,
            None => self.bench.insert(Bench::new(renderer)?),
        })
    }
}

impl Scene {
    /// Shows another subject. A new one is looked at whole; a changed one from where the person
    /// looks already.
    pub(crate) fn want(&mut self, staged: Staged, is_new: bool) {
        self.centered = Orbit::framing(staged.bounds());
        if is_new {
            self.orbit = self.centered;
        }
        self.wanted = Some(staged);
        self.is_stale = true;
    }

    /// Shows the mesh someone edits, or none.
    pub(crate) fn edit(&mut self, piece: Option<Workpiece>) {
        self.piece = Some(piece);
        self.is_stale = true;
    }

    /// Shows a picture on the edited mesh, by its UV map.
    pub(crate) fn dress(&mut self, backdrop: Option<Arc<Backdrop>>) {
        self.dress = Some(backdrop);
        self.pieces.clear();
        self.is_stale = true;
    }

    /// Lights that picture another way.
    pub(crate) fn shade(&mut self, shade: Shade) {
        self.shade = shade;
        self.is_stale = true;
    }

    /// Changes pieces of that picture.
    pub(crate) fn redraw(&mut self, pieces: &[Arc<Piece>]) {
        self.pieces.extend_from_slice(pieces);
        self.is_stale = true;
    }

    pub(crate) fn recenter(&mut self) {
        self.orbit.look_like(&self.centered);
        self.is_stale = true;
    }

    pub(crate) fn frame(&mut self, bounds: Bounds) {
        self.orbit.frame(bounds);
        self.is_stale = true;
    }

    pub(crate) fn look(&mut self, look: Look) {
        self.orbit.look(look);
        self.is_stale = true;
    }

    pub(crate) fn is_flat(&self) -> bool {
        self.orbit.is_flat()
    }

    pub(crate) fn flatten(&mut self, is_flat: bool) {
        self.orbit.flatten(is_flat);
        self.is_stale = true;
    }

    fn draft(&mut self, ctx: SceneCtx<'_>) -> Option<Draft> {
        let size = PixelSize::new(ctx.width, ctx.height);
        self.is_stale |= self.size != size;
        self.size = size;
        std::mem::take(&mut self.is_stale).then(|| Draft {
            staged: self.wanted.take(),
            piece: self.piece.take(),
            dress: self.dress.take(),
            shade: self.shade,
            pieces: std::mem::take(&mut self.pieces),
            camera: self.orbit.camera(ctx.aspect()),
            distance: self.orbit.distance(),
        })
    }

    fn press_keypad(&mut self, key: Key, held: Modifiers) -> bool {
        self.look(match (key, held.control) {
            (Key::Char('1'), false) => Look::Front,
            (Key::Char('1'), true) => Look::Back,
            (Key::Char('3'), false) => Look::Right,
            (Key::Char('3'), true) => Look::Left,
            (Key::Char('7'), false) => Look::Top,
            (Key::Char('7'), true) => Look::Bottom,
            (Key::Char('5'), _) => {
                self.flatten(!self.is_flat());
                return true;
            }
            _ => return false,
        });
        true
    }
}

/// How a camera shows places on a viewport of this size, in its own points.
pub(crate) fn sight(camera: &Camera, size: Vec2) -> Option<View> {
    let space = ClipSpace {
        y: NdcY::Down,
        depth: NdcDepth::ReversedZeroToOne,
    };
    View::new(
        camera.view_projection(),
        Viewport::new(Vec2::ZERO, size),
        space,
    )
}

impl Seen for Scene {
    fn sight(&self, size: Vec2) -> Option<View> {
        sight(&self.orbit.camera(size.x / size.y.max(1.0)), size)
    }

    fn travel(&mut self, travel: Travel, by: Vec2, size: Vec2) {
        match travel {
            Travel::Turn => self.orbit.turn(by.x, by.y),
            Travel::Pan => self.orbit.pan(by.x, by.y, size.y),
            Travel::Dolly => self.orbit.dolly(-by.y * 0.05),
        }
        self.is_stale = true;
    }

    fn zoom(&mut self, notches: f32, _: Vec2, _: Vec2) {
        self.orbit.dolly(notches);
        self.is_stale = true;
    }

    fn look_around(&mut self, key: Key, location: KeyLocation, held: Modifiers, _: Vec2) -> bool {
        if location == KeyLocation::Keypad && self.press_keypad(key, held) {
            return true;
        }
        match key {
            Key::ArrowLeft => self.orbit.turn(-TURN_PER_KEY, 0.0),
            Key::ArrowRight => self.orbit.turn(TURN_PER_KEY, 0.0),
            Key::ArrowUp => self.orbit.turn(0.0, -TURN_PER_KEY),
            Key::ArrowDown => self.orbit.turn(0.0, TURN_PER_KEY),
            Key::Char('+' | '=') if held == Modifiers::NONE => self.orbit.dolly(1.0),
            Key::Char('-') if held == Modifiers::NONE => self.orbit.dolly(-1.0),
            _ => return false,
        }
        self.is_stale = true;
        true
    }
}
