use rikka_ui::{Styled, TextRun, hash_of, measure_text, palette};
use std::sync::Arc;

use rikka_app::prelude::{Element, Inset, PaintCtx, RoundedRect, Space, Widget, lazy_column};
use rikka_theme::Palette;
use rikka_types::{Color, Rect};
use rikka_ui::{IconGlyph, motion as tokens};
use rikka_widgets::Collection;

use crate::listing::{Line, Listing};
use crate::manager::Manager;
use crate::mark::Mark;

const ROW: f32 = 54.0;
const PAD: f32 = 14.0;
const GAP: f32 = 10.0;
const ICON: f32 = 20.0;
const TRAILING: f32 = 120.0;
const TITLE: f32 = 13.5;
const SECONDARY: f32 = 12.0;
const TINT: &str = "mark.tint";
const POP: &str = "mark.pop";

pub(crate) struct Packages {
    listing: Arc<Listing>,
    selected: Option<usize>,
}

impl Packages {
    pub(crate) fn new(listing: Listing, selected: Option<usize>) -> Self {
        Self {
            listing: Arc::new(listing),
            selected,
        }
    }

    pub(crate) fn view(self, ordering: Option<&str>, shown: usize) -> Collection {
        let count = self.listing.len();
        let selected = self.selected;
        let listing = self.listing;
        let named = Arc::clone(&listing);
        lazy_column(count, move |slot| {
            Element::new(Row {
                listing: Arc::clone(&listing),
                index: slot.index,
                selected: selected == Some(slot.index),
            })
            .fill_width()
            .height(ROW)
        })
        .uniform(ROW)
        .gap(Space::HAIR)
        .padding(Inset::xy(6.0, 4.0))
        .selected(selected)
        .lit(true)
        .named(move |at| match named.attribute(at) {
            Some(attribute) => hash_of(attribute),
            None => hash_of(("row", at)),
        })
        .orders_by(ordering)
        .shows(shown)
        .on_select(|manager: &mut Manager, index: usize| manager.select(index))
    }
}

struct Row {
    listing: Arc<Listing>,
    index: usize,
    selected: bool,
}

#[derive(Default)]
struct Seen {
    mark: Option<Mark>,
}

impl Row {
    fn paint_attribute(
        &self,
        ctx: &mut PaintCtx<'_>,
        palette: &Palette,
        line: &Line<'_>,
        rect: Rect,
    ) {
        let attribute = TextRun::new(line.attribute.to_owned(), TITLE)
            .medium()
            .no_wrap();
        let width = measure_text(&attribute, None).width;
        ctx.clipped(RoundedRect::new(rect, 0.0), |ctx| {
            ctx.draw_text(rect, attribute, palette.ink(self.selected));
        });

        let x = rect.origin.x + width + GAP;
        let room = Rect::new(
            x,
            rect.origin.y,
            (rect.max_x() - x).max(0.0),
            rect.size.height,
        );
        let version = secondary(line.version);
        ctx.clipped(RoundedRect::new(room, 0.0), |ctx| {
            ctx.draw_text(room, version, palette.text_muted);
        });
    }

    fn paint_trailing(&self, ctx: &mut PaintCtx<'_>, tint: Color, text: &str, rect: Rect) {
        let run = secondary(text);
        let width = measure_text(&run, None).width;
        let placed = Rect::new(
            rect.max_x() - width.min(rect.size.width),
            rect.origin.y,
            width.min(rect.size.width),
            rect.size.height,
        );
        ctx.clipped(RoundedRect::new(placed, 0.0), |ctx| {
            ctx.draw_text(placed, run, tint);
        });
    }

    fn paint_mark(&self, seen: &mut Seen, ctx: &mut PaintCtx<'_>, line: &Line<'_>, rect: Rect) {
        let target = line.mark.tint(&palette());
        if seen.mark != Some(line.mark) {
            match seen.mark {
                Some(_) => ctx.restart(POP),
                None => {
                    ctx.jump(TINT, target);
                    ctx.jump(POP, 1.0_f32);
                }
            }
            seen.mark = Some(line.mark);
        }
        let tint = ctx.animate_curve(TINT, target, tokens::COLOR);
        let shown = ctx.play(POP, tokens::POP);
        ctx.popped(shown, rect.center(), |ctx| {
            ctx.draw_icon(rect, IconGlyph::from(line.mark.symbol()).spec(ICON), tint);
        });
    }
}

fn secondary(text: &str) -> TextRun {
    TextRun::new(text.to_owned(), SECONDARY).no_wrap()
}

impl Widget for Row {
    type State = Seen;

    fn paint(&self, seen: &mut Seen, ctx: &mut PaintCtx<'_>) {
        let Some(line) = self.listing.line(self.index) else {
            return;
        };
        let palette = palette();
        let rect = ctx.bounds();

        self.paint_mark(
            seen,
            ctx,
            &line,
            Rect::new(rect.origin.x + PAD, rect.origin.y, ICON, rect.size.height),
        );

        let left = rect.origin.x + PAD + ICON + GAP;
        let right = rect.max_x() - PAD - TRAILING;
        let (top, bottom) = (rect.origin.y + 10.0, rect.origin.y + 30.0);

        self.paint_attribute(
            ctx,
            &palette,
            &line,
            Rect::new(left, top, (right - GAP - left).max(0.0), 18.0),
        );
        let description = secondary(line.description);
        let room = Rect::new(left, bottom, (right - GAP - left).max(0.0), 16.0);
        ctx.clipped(RoundedRect::new(room, 0.0), |ctx| {
            ctx.draw_text(room, description, palette.text_muted);
        });

        if let Some(label) = line.mark.label() {
            self.paint_trailing(
                ctx,
                line.mark.tint(&palette),
                &label,
                Rect::new(right, top, TRAILING, 18.0),
            );
        }
    }
}
