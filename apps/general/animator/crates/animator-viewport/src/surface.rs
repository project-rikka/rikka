use std::cell::Cell;

use animator_cast::SurfacePurpose;
use animator_geometry::Ray;
use animator_stage::{Lens, PickFilter, PickReply, PickSubject, Stage, SurfaceHit};
use rikka_app::prelude::*;
use rikka_ui::motion;
use tokio::sync::oneshot::error::TryRecvError;

use crate::Gesture;

const HINT: &str = "animator.surface.hint";
const HINT_TEXT: f32 = 13.0;
const HINT_LINE: f32 = 20.0;
const HINT_PAD: f32 = 12.0;
const HINT_GLYPH: f32 = 16.0;
const HINT_GAP: f32 = 8.0;
const HINT_INSET: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SurfaceAim {
    pub purpose: SurfacePurpose,
    pub filter: PickFilter,
}

#[derive(Debug)]
struct Asked {
    at: Point,
    reply: PickReply,
}

#[derive(Debug, Default)]
pub(crate) struct Picker {
    asked: Option<Asked>,
    wanted: Option<Point>,
    lit: Option<(PickSubject, u32)>,
    hint: Option<Label>,
    click: Option<(Point, PointerButton)>,
}

pub(crate) fn ray_at(stage: &Stage, frame: Rect, at: Point) -> Option<Ray> {
    let (origin, direction) = Lens::new(stage.view_projection()?, frame).ray(at);
    (direction != rikka_model::glam::Vec3::ZERO).then_some(Ray { origin, direction })
}

impl Picker {
    pub(crate) fn press(&mut self, position: Point, button: PointerButton) {
        self.click = Some((position, button));
    }

    pub(crate) fn travel(&mut self, position: Point) {
        if self
            .click
            .is_some_and(|(pressed, _)| pressed.distance(position) >= rikka_ui::DRAG_SLOP)
        {
            self.click = None;
        }
    }

    pub(crate) fn release(&mut self) -> Option<PointerButton> {
        self.click.take().map(|(_, button)| button)
    }

    pub(crate) fn hover(
        &mut self,
        stage: &mut Stage,
        aim: &SurfaceAim,
        frame: Rect,
        position: Option<Point>,
    ) {
        self.wanted = position;
        if position.is_none() {
            self.asked = None;
            self.light(stage, None);
            return;
        }
        self.ask(stage, aim, frame);
    }

    pub(crate) fn poll(&mut self, stage: &mut Stage, aim: Option<&SurfaceAim>, frame: Rect) {
        let Some(aim) = aim else {
            self.leave(stage);
            return;
        };
        if let Some(asked) = &mut self.asked {
            match asked.reply.try_recv() {
                Ok(hit) => {
                    let lit = hit.and_then(|hit| Some((hit.subject, hit.material?)));
                    let at = asked.at;
                    self.asked = None;
                    if self.wanted.is_some() {
                        self.light(stage, lit);
                    }
                    if self.wanted.is_some_and(|wanted| wanted != at) {
                        self.ask(stage, aim, frame);
                    }
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Closed) => self.asked = None,
            }
        }
    }

    fn ask(&mut self, stage: &mut Stage, aim: &SurfaceAim, frame: Rect) {
        if self.asked.is_some() {
            return;
        }
        let Some(at) = self.wanted else {
            return;
        };
        let Some(ray) = ray_at(stage, frame, at) else {
            return;
        };
        self.asked = Some(Asked {
            at,
            reply: stage.pick(ray, aim.filter),
        });
    }

    fn light(&mut self, stage: &mut Stage, lit: Option<(PickSubject, u32)>) {
        if self.lit != lit {
            self.lit = lit;
            stage.hover_surface(lit);
        }
    }

    fn leave(&mut self, stage: &mut Stage) {
        self.asked = None;
        self.wanted = None;
        self.click = None;
        self.light(stage, None);
    }

    pub(crate) fn paint_hint(
        &mut self,
        ctx: &mut PaintCtx<'_>,
        frame: Rect,
        aim: Option<&SurfaceAim>,
    ) {
        if let Some(aim) = aim {
            self.hint = Some(crate::wording::surface_hint(aim.purpose));
        }
        let shown = ctx.presence(HINT, aim.is_some(), motion::POP, motion::POP_OUT);
        if shown <= 0.0 {
            self.hint = None;
            return;
        }
        let Some(hint) = &self.hint else {
            return;
        };
        let run = TextRun::new(hint.to_string(), HINT_TEXT).medium().no_wrap();
        let cancel =
            TextRun::new(crate::wording::surface_cancel().to_string(), HINT_TEXT).no_wrap();
        let (said, escaped) = (
            measure_text(&run, None).width,
            measure_text(&cancel, None).width,
        );
        let width = HINT_PAD * 2.0 + HINT_GLYPH + HINT_GAP * 2.0 + said + escaped;
        let at = Rect::new(
            frame.center().x - width / 2.0,
            frame.y() + HINT_INSET,
            width,
            HINT_LINE + HINT_PAD,
        );
        ctx.popped(shown, Point::new(at.center().x, at.y()), |ctx| {
            let palette = palette();
            ctx.draw_quad(
                Quad::new(at)
                    .fill(palette.surface.scale_alpha(0.88))
                    .radius(at.height() / 2.0),
            );
            let line = at.y() + HINT_PAD / 2.0;
            let glyph = Rect::new(
                at.x() + HINT_PAD,
                line + (HINT_LINE - HINT_GLYPH) / 2.0,
                HINT_GLYPH,
                HINT_GLYPH,
            );
            ctx.draw_icon(
                glyph,
                IconGlyph::from(MaterialSymbol::TOUCH_APP).spec(HINT_GLYPH),
                palette.accent,
            );
            let text = glyph.max_x() + HINT_GAP;
            ctx.draw_text(
                Rect::new(text, line, said + 2.0, HINT_LINE),
                run.clone(),
                palette.text,
            );
            ctx.draw_text(
                Rect::new(text + said + HINT_GAP, line, escaped + 2.0, HINT_LINE),
                cancel.clone(),
                palette.text_muted,
            );
        });
    }
}

pub(crate) fn deliver(
    on_gesture: &Handler<(Gesture,)>,
    purpose: SurfacePurpose,
    reply: PickReply,
    ctx: &mut EventCtx<'_>,
) {
    let done = on_gesture
        .clone()
        .map(move |(hit,): (Option<SurfaceHit>,)| (Gesture::Surface(purpose, hit),));
    let reply = Cell::new(Some(reply));
    let waiting = Handler::from_fn(move |_, ()| {
        let reply = reply.take()?;
        spawn(async move { reply.await.ok().flatten() }, done.clone());
        Some(())
    });
    ctx.call(&waiting, ());
}
