use rikka_settings::session::appearance::TaskbarPosition;
use rikka_text::IconSpec;
use rikka_types::{Point, Rect, Size};
use rikka_ui::{Element, Layout, Length, MaterialSymbol, PaintCtx, View, Widget, motion, palette};
use shell_kit::taskbar::Edge;

use crate::axis;
use crate::cluster::{DEPTH, INSET, SYMBOL};
use crate::tray::MARK;

const UNFOLDED: &str = "tray.chevron.unfolded";
const ATTENTION: &str = "tray.chevron.attention";

#[derive(Debug)]
pub(super) struct Chevron {
    unfolded: bool,
    attention: bool,
    edge: Edge,
}

impl Chevron {
    #[must_use]
    pub(crate) fn new(unfolded: bool, attention: bool, edge: Edge) -> Chevron {
        Chevron {
            unfolded,
            attention,
            edge,
        }
    }

    fn symbols(&self) -> (MaterialSymbol, MaterialSymbol) {
        match self.edge.position() {
            TaskbarPosition::Top => (MaterialSymbol::EXPAND_MORE, MaterialSymbol::EXPAND_LESS),
            TaskbarPosition::Bottom => (MaterialSymbol::EXPAND_LESS, MaterialSymbol::EXPAND_MORE),
            TaskbarPosition::Left => (MaterialSymbol::CHEVRON_RIGHT, MaterialSymbol::CHEVRON_LEFT),
            TaskbarPosition::Right => (MaterialSymbol::CHEVRON_LEFT, MaterialSymbol::CHEVRON_RIGHT),
        }
    }
}

impl Widget for Chevron {
    type State = ();

    fn layout(&self) -> Layout {
        let size = axis::size(self.edge.axis(), SYMBOL + INSET * 2.0, SYMBOL + DEPTH * 2.0);
        Layout::row()
            .size(Length::px(size.width), Length::px(size.height))
            .fixed()
    }

    fn paint(&self, _state: &mut (), ctx: &mut PaintCtx<'_>) {
        let bounds = ctx.bounds();
        let palette = palette();
        let target = if self.unfolded { 1.0 } else { 0.0 };
        let unfolded = ctx
            .animate_curve(UNFOLDED, target, motion::COLOR)
            .clamp(0.0, 1.0);
        let (inward, outward) = self.symbols();
        let rect = Rect::from_center(bounds.center(), Size::new(SYMBOL, SYMBOL));
        for (symbol, share) in [(inward, 1.0 - unfolded), (outward, unfolded)] {
            if share > 0.0 {
                ctx.draw_icon(
                    rect,
                    IconSpec::new(symbol.codepoint(), SYMBOL),
                    palette.text.scale_alpha(share),
                );
            }
        }
        let target = if self.attention { 1.0 } else { 0.0 };
        let attention = ctx.animate_curve(ATTENTION, target, motion::LIFT).max(0.0);
        if attention > 0.0 {
            let inset = self.edge.axis().point(INSET / 2.0, DEPTH);
            let corner = Point::new(bounds.max_x() - inset.x, bounds.y() + inset.y);
            ctx.draw_circle(corner, MARK * attention, palette.accent);
        }
    }

    fn same(&self, other: &Self) -> bool {
        self.unfolded == other.unfolded
            && self.attention == other.attention
            && self.edge == other.edge
    }

    fn debug_name(&self) -> &'static str {
        "TrayChevron"
    }
}

impl View for Chevron {
    fn build(self) -> Element {
        Element::new(self)
    }
}
