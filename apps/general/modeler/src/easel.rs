use std::sync::Arc;

use glam::Vec2;
use modeler_session::Manner;
use rikka_app::prelude::*;
use rikka_spatial::View as Projection;
use rikka_sync::Mutex;
use rikka_types::{KeyLocation, ToolKind};
use rikka_ui::Action;

use crate::gizmo::{Gizmo, Handle};
use crate::tip::Tip;

const MARQUEE_FILL: f32 = 0.12;

/// What the pointer and the keys do on the model, with places counted from its corner.
#[derive(Clone, Debug)]
pub(crate) enum Pointing {
    Move {
        at: Vec2,
        size: Vec2,
        manner: Manner,
        /// Every place on the way, and how hard a pen was pressed there.
        path: Vec<(Vec2, f32)>,
    },
    Press {
        at: Vec2,
        size: Vec2,
        modifiers: Modifiers,
        handle: Option<Handle>,
        pressure: f32,
        is_eraser: bool,
    },
    Release {
        at: Vec2,
        modifiers: Modifiers,
    },
    Cancel,
    Key(Key, Modifiers),
    Step(bool),
}

/// What an [`Easel`] lies over: it knows where places are on the screen and can be looked around
/// in.
pub(crate) trait Seen: Send + 'static {
    /// How places lie on a viewport of this size, in its own points.
    fn sight(&self, size: Vec2) -> Option<Projection>;

    fn travel(&mut self, travel: Travel, by: Vec2, size: Vec2);

    fn zoom(&mut self, notches: f32, at: Vec2, size: Vec2);

    /// Answers whether the key meant looking around.
    fn look_around(&mut self, key: Key, location: KeyLocation, held: Modifiers, size: Vec2)
    -> bool;
}

/// Takes the pointer and the keys over what is edited, and draws the handles above it.
pub(crate) struct Easel<S> {
    pub(crate) seen: Arc<Mutex<S>>,
    /// Takes the keys as soon as it is there.
    pub(crate) is_first: bool,
    pub(crate) gizmo: Option<Gizmo>,
    pub(crate) marquee: Option<(Vec2, Vec2)>,
    /// A part is being edited, so that presses mean the mesh.
    pub(crate) edits: bool,
    /// A movement follows the pointer and takes every key.
    pub(crate) is_moving: bool,
    /// The surface under a brush, and how large the brush is.
    pub(crate) brush: Option<Tip>,
    pub(crate) on_point: Action<(Pointing,)>,
}

impl<S> std::fmt::Debug for Easel<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Easel")
            .field("edits", &self.edits)
            .field("is_moving", &self.is_moving)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Travel {
    Turn,
    Pan,
    Dolly,
}

#[derive(Debug, Default)]
pub(crate) struct EaselState {
    travel: Option<(Point, Travel)>,
    is_pressed: bool,
    lit: Option<Handle>,
    modifiers: Modifiers,
    /// Where the pointer is, while it is here.
    over: Option<Vec2>,
}

/// How hard a pen is pressed. A mouse always presses fully.
fn pressure(ctx: &EventCtx<'_>) -> f32 {
    let pen = ctx.stylus();
    pen.and_then(|pen| pen.sample().pressure).unwrap_or(1.0)
}

fn manner(modifiers: Modifiers) -> Manner {
    Manner {
        snaps: modifiers.control,
        is_fine: modifiers.shift,
    }
}

impl<S: Seen> Easel<S> {
    fn travel(&self, button: PointerButton, modifiers: Modifiers) -> Option<Travel> {
        let is_middle = button == PointerButton::Middle;
        let is_free = button == PointerButton::Primary && !self.edits && !self.is_moving;
        if !is_middle && !is_free {
            return None;
        }
        Some(match (modifiers.shift, modifiers.control) {
            (true, _) => Travel::Pan,
            (_, true) => Travel::Dolly,
            _ => Travel::Turn,
        })
    }
}

impl<S: Seen> Widget for Easel<S> {
    type State = EaselState;

    fn paint(&self, state: &mut EaselState, ctx: &mut PaintCtx<'_>) {
        let bounds = ctx.bounds();
        let size = Vec2::new(bounds.width(), bounds.height());
        if let Some(gizmo) = self.gizmo.filter(|_| !self.is_moving)
            && let Some(view) = self.seen.lock().sight(size)
        {
            gizmo.paint(ctx, &view, state.lit);
        }
        if let (Some(tip), Some(at)) = (&self.brush, state.over)
            && let Some(view) = self.seen.lock().sight(size)
        {
            tip.paint(ctx, &view, at);
        }
        if let Some((from, to)) = self.marquee {
            let (low, high) = (from.min(to), from.max(to));
            let rect = Rect::new(
                bounds.x() + low.x,
                bounds.y() + low.y,
                high.x - low.x,
                high.y - low.y,
            );
            let accent = palette().accent;
            ctx.draw_quad(
                Quad::new(rect)
                    .fill(accent.scale_alpha(MARQUEE_FILL))
                    .stroke(1.0, accent),
            );
        }
    }

    fn event(&self, state: &mut EaselState, event: &Event, ctx: &mut EventCtx<'_>) {
        let bounds = ctx.bounds();
        let size = Vec2::new(bounds.width(), bounds.height());
        let local = |at: Point| Vec2::new(at.x - bounds.x(), at.y - bounds.y());
        let point = |ctx: &mut EventCtx<'_>, pointing: Pointing| {
            ctx.act(&self.on_point, (pointing,));
        };
        if let Event::PointerPressed { modifiers, .. }
        | Event::KeyPressed { modifiers, .. }
        | Event::KeyReleased { modifiers, .. } = *event
        {
            state.modifiers = modifiers;
        }
        match *event {
            Event::PointerPressed {
                position,
                button,
                modifiers,
            } => {
                ctx.request_focus();
                if let Some(travel) = self.travel(button, modifiers) {
                    state.travel = Some((position, travel));
                    ctx.capture_pointer();
                    return;
                }
                match button {
                    PointerButton::Primary => {
                        let at = local(position);
                        let handle = self.gizmo.filter(|_| !self.is_moving).and_then(|gizmo| {
                            let view = self.seen.lock().sight(size)?;
                            gizmo.hit(&view, at)
                        });
                        state.is_pressed = true;
                        ctx.capture_pointer();
                        point(
                            ctx,
                            Pointing::Press {
                                at,
                                size,
                                modifiers,
                                handle,
                                pressure: pressure(ctx),
                                is_eraser: ctx
                                    .stylus()
                                    .is_some_and(|pen| pen.tool.kind == ToolKind::Eraser),
                            },
                        );
                    }
                    PointerButton::Secondary => point(ctx, Pointing::Cancel),
                    _ => {}
                }
            }
            Event::PointerMoved(position) => {
                if let Some((before, travel)) = state.travel {
                    state.travel = Some((position, travel));
                    let by = Vec2::new(position.x - before.x, position.y - before.y);
                    self.seen.lock().travel(travel, by, size);
                    ctx.request_paint();
                    return;
                }
                let at = local(position);
                state.over = Some(at);
                if self.brush.is_some() {
                    ctx.request_paint();
                }
                if let Some(gizmo) = self.gizmo.filter(|_| !self.is_moving) {
                    let view = self.seen.lock().sight(size);
                    let lit = view.and_then(|view| gizmo.hit(&view, at));
                    if std::mem::replace(&mut state.lit, lit) != lit {
                        ctx.request_paint();
                    }
                }
                if self.edits {
                    let manner = manner(state.modifiers);
                    let path = match ctx.stylus() {
                        Some(pen) => {
                            let samples = pen.samples().iter();
                            samples
                                .map(|one| (local(one.position), one.pressure.unwrap_or(1.0)))
                                .collect()
                        }
                        None => vec![(at, 1.0)],
                    };
                    point(
                        ctx,
                        Pointing::Move {
                            at,
                            size,
                            manner,
                            path,
                        },
                    );
                }
            }
            Event::PointerReleased {
                position,
                modifiers,
                ..
            } => {
                ctx.release_pointer();
                if state.travel.take().is_none() && std::mem::take(&mut state.is_pressed) {
                    let at = local(position);
                    point(ctx, Pointing::Release { at, modifiers });
                }
            }
            Event::PointerLeft | Event::PointerExited => {
                state.over = None;
                ctx.request_paint();
            }
            Event::PointerCancelled => {
                state.travel = None;
                if std::mem::take(&mut state.is_pressed) {
                    point(ctx, Pointing::Cancel);
                }
            }
            Event::Scroll {
                delta, position, ..
            } => {
                let notches = delta.zoom();
                let at = local(position);
                if self.is_moving {
                    point(ctx, Pointing::Step(notches > 0.0));
                } else {
                    self.seen.lock().zoom(notches, at, size);
                }
                ctx.request_paint();
            }
            Event::KeyPressed {
                key,
                location,
                modifiers,
                ..
            } => {
                if self.is_moving {
                    point(ctx, Pointing::Key(key, modifiers));
                    ctx.set_handled();
                    ctx.request_paint();
                } else if self.seen.lock().look_around(key, location, modifiers, size) {
                    ctx.set_handled();
                    ctx.request_paint();
                }
            }
            _ => {}
        }
    }

    fn behavior(&self, _state: &EaselState) -> Behavior {
        let usual = Behavior::FOCUSABLE | Behavior::TAKES_TAB;
        match self.is_first {
            true => usual | Behavior::TAKES_FOCUS,
            false => usual,
        }
    }
}
