use animator_cast::PropId;
use animator_stage::{CameraItem, CameraMarks, Lens};
use rikka_app::prelude::*;
use rikka_model::glam::Vec3;
use rikka_ui::motion;

use crate::strokes::{FREE_TINT, polyline};

const BODY: f32 = 0.18;
const RIDGE: f32 = 0.45;
const IDLE: f32 = 0.75;
const TINT: &str = "animator.cameras.tint";
const CHIP: &str = "animator.cameras.chip";
const CHIP_WIDTH: &str = "animator.cameras.chip-width";
const CHIP_HINT: &str = "animator.cameras.chip-hint";
const CHIP_GLYPH: f32 = 16.0;
const CHIP_TEXT: f32 = 12.0;
const CHIP_LINE: f32 = 18.0;
const CHIP_PAD: f32 = 8.0;
const CHIP_GAP: f32 = 6.0;
const CHIP_INSET: f32 = 10.0;

pub(crate) struct Cameras<'a> {
    pub(crate) marks: Option<&'a CameraMarks>,
    pub(crate) chosen: Option<PropId>,
    pub(crate) aspect: f32,
    pub(crate) rect: Rect,
    pub(crate) outlined: bool,
    pub(crate) refused: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Chip {
    name: Option<String>,
}

impl Chip {
    pub(crate) fn paint(&mut self, ctx: &mut PaintCtx<'_>, cameras: &Cameras<'_>) {
        let through = cameras.marks.and_then(|marks| {
            let id = marks.through?;
            marks.items.iter().find(|item| item.id == id)
        });
        if let Some(item) = through {
            self.name = Some(item.name.clone());
        }
        let shown = ctx.presence(CHIP, through.is_some(), motion::POP, motion::POP_OUT);
        if shown <= 0.0 {
            self.name = None;
            return;
        }
        let Some(name) = &self.name else {
            return;
        };
        let hinted = ctx.animate_curve(
            CHIP_HINT,
            f32::from(u8::from(cameras.refused && through.is_some())),
            motion::COLOR,
        );
        chip(ctx, cameras.rect, name, shown, hinted);
    }
}

pub(crate) fn paint(ctx: &mut PaintCtx<'_>, cameras: &Cameras<'_>) {
    let Some(marks) = cameras.marks else {
        return;
    };
    let lens = Lens::new(marks.view_projection, cameras.rect);
    let accent = palette().accent;
    for item in marks.items.iter().filter(|_| cameras.outlined) {
        if Some(item.id) == marks.through {
            continue;
        }
        let wanted = match Some(item.id) == cameras.chosen {
            true => accent,
            false => FREE_TINT.scale_alpha(IDLE),
        };
        let tint = ctx.animate_curve((TINT, item.id), wanted, motion::HOVER);
        outline(ctx, &lens, item, cameras.aspect, tint);
    }
}

fn outline(ctx: &mut PaintCtx<'_>, lens: &Lens, item: &CameraItem, aspect: f32, tint: Color) {
    let eye = item.view.eye();
    let corners = item.view.frustum(aspect, BODY);
    for corner in corners {
        polyline(ctx, lens, [eye, corner], tint);
    }
    polyline(ctx, lens, corners.iter().copied().chain([corners[0]]), tint);
    let top = (corners[0] + corners[1]) * 0.5;
    let rise = (corners[0] - corners[3]) * RIDGE;
    let across = (corners[1] - corners[0]) * 0.25;
    let ridge: [Vec3; 4] = [top - across, top + rise, top + across, top - across];
    polyline(ctx, lens, ridge, tint);
}

fn chip(ctx: &mut PaintCtx<'_>, rect: Rect, name: &str, shown: f32, hinted: f32) {
    let run = TextRun::new(name, CHIP_TEXT).medium().no_wrap();
    let named = measure_text(&run, None).width;
    let hint = tr!("animator.cameras.cut_hint").to_string();
    let hint_run = TextRun::new(hint, CHIP_TEXT).no_wrap();
    let hint_width = measure_text(&hint_run, None).width;
    let wanted = match hinted > 0.5 {
        true => named.max(hint_width),
        false => named,
    };
    let width = ctx.animate_curve(CHIP_WIDTH, wanted, motion::MORPH);
    let height = CHIP_LINE * (1.0 + hinted) + CHIP_PAD;
    let at = Rect::new(
        rect.x() + CHIP_INSET,
        rect.y() + CHIP_INSET,
        CHIP_PAD * 2.0 + CHIP_GLYPH + CHIP_GAP + width,
        height,
    );
    ctx.popped(shown, Point::new(at.x(), at.y()), |ctx| {
        chip_body(ctx, at, &run, named, (&hint_run, hint_width, hinted));
    });
}

fn chip_body(
    ctx: &mut PaintCtx<'_>,
    at: Rect,
    run: &TextRun,
    width: f32,
    (hint, hint_width, hinted): (&TextRun, f32, f32),
) {
    let palette = palette();
    ctx.draw_quad(
        Quad::new(at)
            .fill(palette.surface.scale_alpha(0.8))
            .radius(Corner::Control),
    );
    let ink = palette.text;
    let line = at.y() + CHIP_PAD / 2.0;
    let glyph = Rect::new(
        at.x() + CHIP_PAD,
        line + (CHIP_LINE - CHIP_GLYPH) / 2.0,
        CHIP_GLYPH,
        CHIP_GLYPH,
    );
    ctx.draw_icon(
        glyph,
        IconGlyph::from(MaterialSymbol::VIDEOCAM).spec(CHIP_GLYPH),
        ink,
    );
    ctx.draw_text(
        Rect::new(glyph.max_x() + CHIP_GAP, line, width + 2.0, CHIP_LINE),
        run.clone(),
        ink,
    );
    if hinted > 0.0 {
        ctx.draw_text(
            Rect::new(
                glyph.max_x() + CHIP_GAP,
                line + CHIP_LINE,
                hint_width + 2.0,
                CHIP_LINE,
            ),
            hint.clone(),
            palette.text_muted.scale_alpha(hinted),
        );
    }
}
