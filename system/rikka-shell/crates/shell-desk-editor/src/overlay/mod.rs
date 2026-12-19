mod chrome;
mod guides;
mod marks;
mod toolbar;

use desk_layout::{Area, Layout, WidgetId};
use rikka_types::{CornerRadii, Rect, RoundedRect};
use rikka_ui::{Behavior, Element, Layout as Flow, Length, PaintCtx, View, Widget, motion, theme};
use shell_kit::taskbar::Shape;

use crate::editor_canvas::card_radius;
use crate::session::Session;

const HOVER_RING: &str = "hover-ring";
const SELECTION_RING: &str = "selection-ring";
const TOOLS: &str = "tools";

pub(crate) struct Overlay {
    pub(crate) session: Session,
    pub(crate) area: Area,
    pub(crate) layout: Layout,
    pub(crate) selected: Option<WidgetId>,
    pub(crate) taskbar: Option<Shape>,
}

#[derive(Debug, Default)]
pub(crate) struct OverlayState {
    hover: Option<Rect>,
    ringed: Option<WidgetId>,
    selecting: bool,
}

impl Widget for Overlay {
    type State = OverlayState;

    fn layout(&self) -> Flow {
        Flow::column().size(Length::FILL, Length::FILL)
    }

    fn behavior(&self, _state: &OverlayState) -> Behavior {
        Behavior::INERT
    }

    fn paint(&self, state: &mut OverlayState, ctx: &mut PaintCtx<'_>) {
        let Some(shot) = self.session.shot() else {
            return;
        };
        if shot.moving {
            ctx.request_frame();
        }
        let theme = theme().clone();
        let draft = self.session.draft();
        let marks = self.session.marks();
        let layout = draft.as_ref().map_or(&self.layout, |draft| &draft.layout);
        let grabbed = draft.as_ref().and_then(|draft| draft.grabbed);
        let card = RoundedRect::new(shot.card, CornerRadii::uniform(card_radius(shot.spread)));
        ctx.with_opacity(shot.spread, |ctx| {
            ctx.clipped(card, |ctx| {
                if let Some(shape) = self.taskbar {
                    chrome::taskbar(shot.card, shot.projection, shape, &theme, ctx);
                }
            });
        });
        if shot.spread <= 0.0 {
            self.session.lay_tools(Vec::new());
            return;
        }
        let shown = marks::Shown {
            layout,
            area: &self.area,
            projection: shot.projection,
            grabbed,
            theme: &theme,
        };
        ctx.with_opacity(shot.spread, |ctx| {
            let hovering = marks
                .hovered
                .and_then(|hovered| shown.hovered(hovered))
                .filter(|hovered| Some(*hovered) != self.selected)
                .and_then(|hovered| shown.hover_rect(hovered));
            if hovering.is_some() {
                state.hover = hovering;
            }
            let present =
                ctx.progress(HOVER_RING, hovering.is_some(), motion::HOVER, motion::HOVER);
            if let Some(rect) = state.hover.filter(|_| present > 0.0) {
                ctx.with_opacity(present, |ctx| shown.hover_ring(rect, ctx));
            }

            let fresh = !state.selecting && self.selected.is_some();
            state.selecting = self.selected.is_some();
            if self.selected.is_some() {
                state.ringed = self.selected;
            }
            let ring_present = ctx.progress(
                SELECTION_RING,
                self.selected.is_some(),
                motion::COLOR,
                motion::COLOR,
            );
            let mut tools = Vec::new();
            if let Some(id) = state.ringed.filter(|_| ring_present > 0.0) {
                let steady = self.selected.is_some() && !shot.moving && grabbed.is_none();
                let tools_present = ctx.progress(TOOLS, steady, motion::BOUNCE, motion::POP_OUT);
                if let Some(selection) = shown.selection(id, fresh, ctx) {
                    ctx.with_opacity(ring_present, |ctx| {
                        shown.ring(selection.rect, ctx);
                        shown.handles(selection.widget, selection.rect, marks.hovered, ctx);
                    });
                    if tools_present > 0.0 {
                        let bar = shown.bar(selection.widget, marks.hovered);
                        let laid = bar.draw(
                            selection.rect,
                            shot.card,
                            &selection.others,
                            tools_present,
                            &theme,
                            ctx,
                        );
                        if steady {
                            tools = laid;
                        }
                    }
                }
            }
            self.session.lay_tools(tools);
            guides::draw(&marks, shot.projection, &theme, ctx);
            if let Some(drag_preview) = marks.drag_preview {
                ctx.topmost(|ctx| marks::drag_preview(drag_preview, shot.projection, &theme, ctx));
            }
        });
    }

    fn debug_name(&self) -> &'static str {
        "DeskOverlay"
    }
}

impl View for Overlay {
    fn build(self) -> Element {
        Element::new(self)
    }
}

impl std::fmt::Debug for Overlay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Overlay")
            .field("selected", &self.selected)
            .finish_non_exhaustive()
    }
}
