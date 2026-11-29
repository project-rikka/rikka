use rikka_symbols::MaterialSymbol;
use rikka_text::IconSpec;
use rikka_theme::Theme;
use rikka_types::{Color, Rect};
use rikka_ui::{PaintCtx, Quad, motion};

use crate::controls::checkbox::CheckState;
use crate::swap::Swap;

const BORDER: f32 = 1.5;

const RADIUS_RATIO: f32 = 0.3;
const MARKED_RADIUS: f32 = 0.42;

const GLYPH_RATIO: f32 = 0.72;

const SCOPE: &str = "mark";
const GLYPH: &str = "glyph";

struct Mark {
    marked: bool,
    fill: Color,
    radius: f32,
    border: Color,
    glyph: Option<MaterialSymbol>,
    ink: Color,
}

impl Mark {
    fn settled(state: CheckState, theme: &Theme, edge: f32, enabled: bool) -> Mark {
        let palette = theme.palette();
        let marked = state.is_marked();
        let border = theme.dim(palette.text_muted, !enabled);
        Mark {
            marked,
            fill: match marked {
                true => theme.dim(palette.accent, !enabled),
                false => Color::TRANSPARENT,
            },
            radius: edge * if marked { MARKED_RADIUS } else { RADIUS_RATIO },
            border: match marked {
                true => border.with_alpha(0.0),
                false => border,
            },
            glyph: state.glyph(),
            ink: theme.dim(palette.on_accent, !enabled),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct MarkMotion {
    glyph: Option<MaterialSymbol>,
    swap: Swap<MaterialSymbol>,
}

impl MarkMotion {
    pub(crate) fn paint(
        &mut self,
        ctx: &mut PaintCtx<'_>,
        state: CheckState,
        box_rect: Rect,
        enabled: bool,
    ) {
        ctx.motion_scope(SCOPE, |ctx| {
            self.paint_scoped(ctx, state, box_rect, enabled)
        });
    }

    fn paint_scoped(
        &mut self,
        ctx: &mut PaintCtx<'_>,
        state: CheckState,
        box_rect: Rect,
        enabled: bool,
    ) {
        let mark = Mark::settled(state, ctx.theme(), box_rect.width(), enabled);
        let fill = ctx.animate_curve("fill", mark.fill, motion::COLOR);
        let radius = ctx.animate_curve("radius", mark.radius, motion::MORPH);
        let border = ctx.animate_curve("border", mark.border, motion::COLOR);
        let grown = ctx.animate_curve("grown", f32::from(u8::from(mark.marked)), motion::MORPH);
        let mut quad = Quad::new(box_rect).fill(fill).radius(radius);
        if border.a > 0.0 {
            quad = quad.stroke(BORDER, border);
        }
        ctx.draw_quad(quad);

        if let Some(glyph) = mark.glyph {
            self.glyph = Some(glyph);
        }
        let Some(glyph) = self.glyph else {
            return;
        };
        let pivot = box_rect.center();
        for (symbol, shown) in self.swap.advance(ctx, GLYPH, &glyph) {
            if grown <= 0.0 {
                continue;
            }
            let side = (box_rect.width() * GLYPH_RATIO * grown).round();
            let ink = mark.ink.scale_alpha(grown.min(1.0));
            ctx.popped(shown, pivot, |ctx| {
                ctx.draw_icon(box_rect, IconSpec::new(symbol.codepoint(), side), ink);
            });
        }
    }
}
