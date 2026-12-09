use rikka_app::prelude::*;
use rikka_ui::motion;
use video_editor_project::{ClipId, Property};

use crate::editor::VideoEditor;

const SIDE: f32 = 20.0;
const GLYPH: f32 = 14.0;
const RADIUS: f32 = 4.0;
const HOVER: f32 = 0.08;
const UNREACHABLE: f32 = 0.4;
const DIAMOND: &str = "video-editor-key";
const HOVERED: &str = "hovered";
const FILLING: &str = "filling";
const TINT: &str = "tint";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    Here,
    Animated,
    Still,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum DiamondTarget {
    Group,
    Property(Property),
}

#[derive(Debug)]
pub(crate) struct Diamond {
    pub(crate) clip: ClipId,
    pub(crate) keyed: DiamondTarget,
    pub(crate) mark: Mark,
    pub(crate) reachable: bool,
}

impl Diamond {
    fn key(&self) -> (&'static str, ClipId, DiamondTarget) {
        (DIAMOND, self.clip, self.keyed.clone())
    }
}

impl Widget for Diamond {
    type State = ();

    fn paint(&self, _state: &mut (), ctx: &mut PaintCtx<'_>) {
        let palette = palette();
        let bounds = ctx.bounds();
        let hovered = ctx.hovered() && self.reachable;
        let hover = ctx.progress(HOVERED, hovered, motion::HOVER, motion::HOVER);
        if hover > 0.0 {
            ctx.draw_quad(
                Quad::new(bounds)
                    .fill(palette.text.scale_alpha(HOVER * hover))
                    .radius(RADIUS),
            );
        }
        let (fill, color) = match self.mark {
            Mark::Here => (1.0, palette.accent),
            Mark::Animated => (0.0, palette.accent),
            Mark::Still => (0.0, palette.text_muted),
        };
        let color = match self.reachable {
            true => color,
            false => color.scale_alpha(UNREACHABLE),
        };
        let fill = ctx.animate_curve(FILLING, fill, motion::COLOR);
        let color = ctx.animate_curve(TINT, color, motion::COLOR);
        let glyph = Rect::from_center(bounds.center(), Size::new(GLYPH, GLYPH));
        ctx.draw_icon(
            glyph,
            IconGlyph::from(MaterialSymbol::DIAMOND)
                .spec(GLYPH)
                .fill(fill),
            color,
        );
    }

    fn event(&self, _state: &mut (), event: &Event, ctx: &mut EventCtx<'_>) {
        let Event::PointerPressed { button, .. } = event else {
            return;
        };
        let keyed = self.keyed.clone();
        match button {
            PointerButton::Primary if self.reachable => {
                ctx.set_handled();
                ctx.keep_focus();
                ctx.run(move |editor: &mut VideoEditor| match keyed.clone() {
                    DiamondTarget::Group => editor.toggle_group(),
                    DiamondTarget::Property(property) => editor.toggle_key(property),
                });
            }
            PointerButton::Secondary => {
                ctx.set_handled();
                ctx.keep_focus();
                let anchor = Anchor::new(self.key(), AnchorEdge::BelowEnd);
                ctx.run(move |editor: &mut VideoEditor| match keyed.clone() {
                    DiamondTarget::Group => editor.open_group_easing(anchor),
                    DiamondTarget::Property(property) => {
                        editor.open_key_easing(vec![property], anchor)
                    }
                });
            }
            _ => {}
        }
    }

    fn behavior(&self, _state: &()) -> Behavior {
        Behavior::TRACKS_HOVER
    }

    fn same(&self, other: &Diamond) -> bool {
        self.clip == other.clip
            && self.keyed == other.keyed
            && self.mark == other.mark
            && self.reachable == other.reachable
    }
}

impl View for Diamond {
    fn build(self) -> Element {
        let key = self.key();
        let tip = match (self.reachable, self.mark) {
            (false, _) => None,
            (true, Mark::Here) => Some(tr!("video-editor.key.remove")),
            (true, Mark::Animated | Mark::Still) => Some(tr!("video-editor.key.add")),
        };
        let diamond = Element::new(self).size(SIDE, SIDE).keyed(key);
        match tip {
            Some(tip) => diamond.tooltip(tip),
            None => diamond,
        }
    }
}
