use std::sync::Arc;

use glam::camera::rh::view::look_at_mat4;
use glam::{Vec2, Vec3};
use modeler_view::{Backdrop, Bench, Board, Piece, Workpiece};
use rikka_model::Bounds;
use rikka_renderer::Renderer;
use rikka_renderer_3d::{Camera, Frame, ToneMapping, orthographic_reversed};
use rikka_spatial::View;
use rikka_sync::Mutex;
use rikka_types::{Key, KeyLocation, Modifiers, PixelSize};
use rikka_viewport::{SceneCtx, ViewportScene};

use crate::easel::{Seen, Travel};
use crate::scene::sight;

const WHOLE: f32 = 1.12;
const ZOOM_PER_NOTCH: f32 = 1.15;
const PAN_PER_KEY: f32 = 24.0;
const CLOSEST: f32 = 0.004;
const FARTHEST: f32 = 40.0;
const EYE: f32 = 1.0;

pub(crate) type SharedSheet = Arc<Mutex<Sheet>>;

/// Draws a sheet, and alone holds what lies on the GPU for it.
pub(crate) struct Spread {
    sheet: SharedSheet,
    board: Option<Board>,
    bench: Option<Bench>,
}

/// The UV map of the edited mesh, looked at from straight above.
pub(crate) struct Sheet {
    backdrop: Option<Option<Arc<Backdrop>>>,
    pieces: Vec<Arc<Piece>>,
    piece: Option<Workpiece>,
    center: Vec2,
    /// What the view shows from bottom to top.
    height: f32,
    /// The whole image is shown, however the view is shaped.
    is_whole: bool,
    size: PixelSize,
    is_stale: bool,
}

impl Default for Sheet {
    fn default() -> Sheet {
        Sheet {
            backdrop: None,
            pieces: Vec::new(),
            piece: None,
            center: Vec2::splat(0.5),
            height: WHOLE,
            is_whole: true,
            size: PixelSize::default(),
            is_stale: true,
        }
    }
}

pub(crate) struct Draft {
    backdrop: Option<Option<Arc<Backdrop>>>,
    pieces: Vec<Arc<Piece>>,
    piece: Option<Workpiece>,
    camera: Camera,
}

impl ViewportScene for Spread {
    type Draft = Draft;

    fn build(&mut self, ctx: SceneCtx<'_>) -> Option<Draft> {
        self.sheet.lock().draft(ctx)
    }

    fn record(&mut self, draft: Draft, renderer: &mut Renderer) -> Option<Frame> {
        match self.drawn(draft, renderer) {
            Ok(frame) => Some(frame),
            Err(error) => {
                tracing::error!(%error, "failed to draw the UV map");
                None
            }
        }
    }
}

impl Spread {
    pub(crate) fn new(sheet: SharedSheet) -> Spread {
        Spread {
            sheet,
            board: None,
            bench: None,
        }
    }

    fn drawn(&mut self, draft: Draft, renderer: &mut Renderer) -> Result<Frame, String> {
        let board = match &mut self.board {
            Some(board) => board,
            None => self.board.insert(Board::new(renderer)),
        };
        if let Some(backdrop) = draft.backdrop {
            board.hang(renderer, backdrop.as_deref())?;
        }
        for piece in &draft.pieces {
            board.redraw(renderer, piece)?;
        }
        let bench = match &mut self.bench {
            Some(bench) => bench,
            None => self.bench.insert(Bench::new(renderer)?),
        };
        if let Some(piece) = draft.piece {
            bench.lay(renderer, piece)?;
        }
        let mut frame = Frame::new(draft.camera);
        frame.tone_mapping(ToneMapping::Clamp);
        board.draw(&mut frame);
        bench.draw(&mut frame);
        Ok(frame)
    }
}

impl Sheet {
    pub(crate) fn lay(&mut self, piece: Workpiece) {
        self.piece = Some(piece);
        self.is_stale = true;
    }

    pub(crate) fn hang(&mut self, backdrop: Option<Arc<Backdrop>>) {
        self.backdrop = Some(backdrop);
        self.pieces.clear();
        self.is_stale = true;
    }

    /// Changes pieces of the picture.
    pub(crate) fn redraw(&mut self, pieces: &[Arc<Piece>]) {
        self.pieces.extend_from_slice(pieces);
        self.is_stale = true;
    }

    /// Shows the whole image.
    pub(crate) fn recenter(&mut self) {
        self.is_whole = true;
        self.show_whole();
    }

    fn show_whole(&mut self) {
        let aspect = match self.size.is_empty() {
            true => 1.0,
            false => self.size.aspect(),
        };
        self.center = Vec2::splat(0.5);
        self.height = WHOLE * (1.0 / aspect).max(1.0);
        self.is_stale = true;
    }

    pub(crate) fn frame(&mut self, bounds: Bounds) {
        let size = bounds.size().truncate();
        let aspect = self.size.aspect();
        self.center = bounds.center().truncate();
        self.height = size.y.max(size.x / aspect).max(CLOSEST) * WHOLE;
        self.is_whole = false;
        self.is_stale = true;
    }

    fn camera(&self, aspect: f32) -> Camera {
        let half = Vec2::new(self.height * aspect, self.height) * 0.5;
        let target = self.center.extend(0.0);
        Camera {
            view: look_at_mat4(target + Vec3::Z * EYE, target, Vec3::Y),
            projection: orthographic_reversed(-half.x, half.x, -half.y, half.y, 0.0, EYE * 2.0),
        }
    }

    fn draft(&mut self, ctx: SceneCtx<'_>) -> Option<Draft> {
        let size = PixelSize::new(ctx.width, ctx.height);
        if self.size != size {
            self.size = size;
            self.is_stale = true;
            if self.is_whole {
                self.show_whole();
            }
        }
        std::mem::take(&mut self.is_stale).then(|| Draft {
            backdrop: self.backdrop.take(),
            pieces: std::mem::take(&mut self.pieces),
            piece: self.piece.take(),
            camera: self.camera(ctx.aspect()),
        })
    }
}

impl Seen for Sheet {
    fn sight(&self, size: Vec2) -> Option<View> {
        sight(&self.camera(size.x / size.y.max(1.0)), size)
    }

    fn travel(&mut self, travel: Travel, by: Vec2, size: Vec2) {
        match travel {
            Travel::Turn | Travel::Pan => {
                self.center += Vec2::new(-by.x, by.y) * self.height / size.y.max(1.0);
                self.is_whole = false;
                self.is_stale = true;
            }
            Travel::Dolly => self.zoom(-by.y * 0.05, size * 0.5, size),
        }
    }

    fn zoom(&mut self, notches: f32, at: Vec2, size: Vec2) {
        let height = (self.height * ZOOM_PER_NOTCH.powf(-notches)).clamp(CLOSEST, FARTHEST);
        let from_middle = (at - size * 0.5) / size.y.max(1.0) * Vec2::new(1.0, -1.0);
        self.center += from_middle * (self.height - height);
        self.height = height;
        self.is_whole = false;
        self.is_stale = true;
    }

    fn look_around(&mut self, key: Key, _: KeyLocation, held: Modifiers, size: Vec2) -> bool {
        if held != Modifiers::NONE {
            return false;
        }
        let by = match key {
            Key::ArrowLeft => Vec2::X,
            Key::ArrowRight => Vec2::NEG_X,
            Key::ArrowUp => Vec2::Y,
            Key::ArrowDown => Vec2::NEG_Y,
            Key::Char('+' | '=') => {
                self.zoom(1.0, size * 0.5, size);
                return true;
            }
            Key::Char('-') => {
                self.zoom(-1.0, size * 0.5, size);
                return true;
            }
            _ => return false,
        };
        self.travel(Travel::Pan, by * PAN_PER_KEY, size);
        true
    }
}
