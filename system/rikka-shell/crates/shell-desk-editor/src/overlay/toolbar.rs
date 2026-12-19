use desk_layout::{Size, WidgetId};
use rikka_theme::{Corner, Theme};
use rikka_types::{Point, Rect, Size as Extent};
use rikka_ui::{IconGlyph, MaterialSymbol, PaintCtx, Quad, TextAlign, TextRun, motion};

use crate::session::Tool;
use crate::sizes;

const CHIP: f32 = 30.0;
const PAD: f32 = 4.0;
pub(crate) const GAP: f32 = 2.0;
const DIVIDE: f32 = 9.0;
const DIVIDER_INSET: f32 = 7.0;
const LIFT: f32 = 12.0;
const BORDER: f32 = 1.0;
const TEXT: f32 = 12.0;
const LINE: f32 = 16.0;
const GLYPH: f32 = 17.0;
const DANGER_ALPHA: f32 = 0.14;
const RADIUS: f32 = Corner::Panel.radius();
const CHIP_RADIUS: f32 = Corner::Panel.nested(PAD);

pub(super) enum Chips {
    Sizes { sizes: &'static [Size], size: Size },
    Span { spanning: bool },
}

pub(super) struct Bar {
    pub(super) widget: WidgetId,
    pub(super) chips: Chips,
    pub(super) hovered: Option<Tool>,
}

enum Face {
    Size(Size),
    Glyph(MaterialSymbol),
}

impl Chips {
    fn faces(&self) -> Vec<(Tool, Face)> {
        match self {
            Chips::Sizes { sizes, .. } => sizes
                .iter()
                .map(|size| (Tool::Size(*size), Face::Size(*size)))
                .collect(),
            Chips::Span { .. } => vec![(Tool::Span, Face::Glyph(MaterialSymbol::WIDTH_FULL))],
        }
    }

    fn selected(&self) -> Option<usize> {
        match self {
            Chips::Sizes { sizes, size } => sizes.iter().position(|each| each == size),
            Chips::Span { spanning } => spanning.then_some(0),
        }
    }
}

impl Bar {
    pub(super) fn draw(
        &self,
        ring: Rect,
        card: Rect,
        others: &[Rect],
        shown: f32,
        theme: &Theme,
        ctx: &mut PaintCtx<'_>,
    ) -> Vec<(Tool, Rect)> {
        let faces = self.chips.faces();
        let bar = self.place(faces.len(), ring, card, others);
        let pivot = match bar.center().y < ring.center().y {
            true => Point::new(bar.center().x, bar.max_y()),
            false => Point::new(bar.center().x, bar.min_y()),
        };
        let mut tools = Vec::new();
        ctx.emerged(shown, pivot, |ctx| {
            tools = self.paint(bar, &faces, theme, ctx)
        });
        tools
    }

    fn paint(
        &self,
        bar: Rect,
        faces: &[(Tool, Face)],
        theme: &Theme,
        ctx: &mut PaintCtx<'_>,
    ) -> Vec<(Tool, Rect)> {
        let palette = theme.palette();
        ctx.draw_pane(
            Quad::new(bar)
                .radius(RADIUS)
                .fill(palette.surface)
                .stroke(BORDER, palette.outline),
        );

        let chip = |index: f32| {
            Rect::new(
                bar.min_x() + PAD + index * (CHIP + GAP),
                bar.min_y() + PAD,
                CHIP,
                CHIP,
            )
        };
        let selected_index = self.chips.selected().map(|index| index as f32);
        let seat = ctx.animate_curve(
            ("seat", self.widget.0),
            selected_index.unwrap_or_default(),
            motion::INDICATOR,
        );
        let lit = ctx.animate_curve(
            ("lit", self.widget.0),
            f32::from(u8::from(selected_index.is_some())),
            motion::COLOR,
        );

        let mut tools = Vec::with_capacity(faces.len() + 1);
        for (index, (tool, _)) in faces.iter().enumerate() {
            let rect = chip(index as f32);
            if self.hovered == Some(*tool) && Some(index as f32) != selected_index {
                ctx.draw_quad(
                    Quad::new(rect)
                        .radius(CHIP_RADIUS)
                        .fill(theme.hover_layer()),
                );
            }
            tools.push((*tool, rect));
        }
        if lit > 0.0 {
            ctx.draw_quad(
                Quad::new(chip(seat))
                    .radius(CHIP_RADIUS)
                    .fill(palette.selection.scale_alpha(lit)),
            );
        }
        for (index, (_, face)) in faces.iter().enumerate() {
            let rect = chip(index as f32);
            let emphasis = (1.0 - (seat - index as f32).abs()).max(0.0);
            let ink = palette.text_muted.mix(palette.on_selection, emphasis * lit);
            match face {
                Face::Size(size) => {
                    let label = sizes::short(*size);
                    let run = TextRun::new(label.as_str(), TEXT)
                        .no_wrap()
                        .medium()
                        .align(TextAlign::Center);
                    let line = Rect::new(rect.min_x(), rect.center().y - LINE / 2.0, CHIP, LINE);
                    ctx.draw_text(line, run, ink);
                }
                Face::Glyph(symbol) => ctx.draw_icon(
                    Rect::from_center(rect.center(), Extent::new(GLYPH, GLYPH)),
                    IconGlyph::from(*symbol).spec(GLYPH),
                    ink,
                ),
            }
        }

        let divider = chip(faces.len() as f32).min_x() - GAP + DIVIDE / 2.0;
        ctx.draw_quad(
            Quad::new(Rect::new(
                divider - BORDER / 2.0,
                bar.min_y() + PAD + DIVIDER_INSET,
                BORDER,
                CHIP - DIVIDER_INSET * 2.0,
            ))
            .fill(palette.outline),
        );

        let remove = Rect::new(bar.max_x() - PAD - CHIP, bar.min_y() + PAD, CHIP, CHIP);
        let ink = match self.hovered == Some(Tool::Remove) {
            true => {
                ctx.draw_quad(
                    Quad::new(remove)
                        .radius(CHIP_RADIUS)
                        .fill(palette.danger.with_alpha(DANGER_ALPHA)),
                );
                palette.danger
            }
            false => palette.text_muted,
        };
        ctx.draw_icon(
            Rect::from_center(remove.center(), Extent::new(GLYPH, GLYPH)),
            IconGlyph::from(MaterialSymbol::DELETE).spec(GLYPH),
            ink,
        );
        tools.push((Tool::Remove, remove));
        tools
    }

    fn place(&self, chips: usize, ring: Rect, card: Rect, others: &[Rect]) -> Rect {
        let count = chips as f32;
        let width = PAD * 2.0 + count * CHIP + (count - 1.0).max(0.0) * GAP + DIVIDE + CHIP;
        let height = PAD * 2.0 + CHIP;
        let x = (ring.center().x - width / 2.0)
            .min(card.max_x() - width - PAD)
            .max(card.min_x() + PAD);
        let above = Rect::new(x, ring.min_y() - LIFT - height, width, height);
        let below = Rect::new(x, ring.max_y() + LIFT, width, height);
        let inside = Rect::new(x, ring.max_y() - LIFT - height, width, height);
        let fits = |bar: &Rect| {
            card.contains_rect(bar) && !others.iter().any(|other| other.intersects(bar))
        };
        match (fits(&above), fits(&below)) {
            (true, _) => above,
            (false, true) => below,
            (false, false) if card.contains_rect(&above) => above,
            (false, false) if card.contains_rect(&below) => below,
            (false, false) => inside,
        }
    }
}
