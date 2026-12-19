use desk_layout::{
    Area, Content, Frame, GAP, Kind, Layout, Place, Size, Spot, Widget, WidgetId, first_vacant,
    vacant,
};
use rikka_seam::SeamClient;
use rikka_settings::session::appearance::UNSET;
use rikka_types::{Point, Rect};
use shell_desk::Board;
use shell_kit::appearance;

use crate::history::{Gesture, History};

#[derive(Clone, Debug)]
pub(crate) struct Editing {
    board: Board,
    history: History,
    seam: SeamClient,
}

impl Editing {
    #[must_use]
    pub(crate) fn new(board: Board, seam: SeamClient) -> Editing {
        Editing {
            board,
            history: History::default(),
            seam,
        }
    }

    #[must_use]
    pub(crate) fn history(&self) -> &History {
        &self.history
    }

    #[must_use]
    pub(crate) fn layout(&self) -> Layout {
        self.board.shown_layout()
    }

    #[must_use]
    pub(crate) fn fresh_id(&self) -> WidgetId {
        self.board.fresh_id()
    }

    pub(crate) fn place(&self, widget: WidgetId, rect: Rect, area: &Area) {
        self.commit(|layout| {
            if let Some(placed) = layout.get_mut(widget) {
                placed.place = placed.place.moved_to(rect, area);
            }
        });
    }

    pub(crate) fn nudge(&self, widget: WidgetId, by: Point, area: &Area) -> Option<Rect> {
        let shown = self.layout().get(widget)?.clone();
        let rect = shown.place.held(shown.rect(area).translate(by), area);
        self.continuing(widget, Gesture::Nudge, |layout| {
            if let Some(moved) = layout.get_mut(widget) {
                moved.place = moved.place.moved_to(rect, area);
            }
        });
        Some(rect)
    }

    pub(super) fn tune(&self, widget: WidgetId, content: Content) {
        self.continuing(widget, Gesture::Tune, |layout| {
            if let Some(tuned) = layout.get_mut(widget)
                && tuned.kind() == content.kind()
            {
                tuned.content = content;
            }
        });
    }

    pub(super) fn reframe(&self, widget: WidgetId, frame: Frame) {
        self.continuing(widget, Gesture::Reframe, |layout| {
            if let Some(framed) = layout.get_mut(widget)
                && framed.place.is_free()
            {
                framed.place = Place::Free(frame);
            }
        });
    }

    pub(super) fn span(&self, widget: WidgetId) {
        self.commit(|layout| {
            if let Some(spanned) = layout.get_mut(widget)
                && let Place::Free(frame) = spanned.place
            {
                spanned.place = Place::Free(Frame::new(0.0, frame.top, 1.0, frame.height));
            }
        });
    }

    pub(super) fn settle(&self) {
        self.history.settle();
    }

    pub(crate) fn insert(
        &self,
        preferred_id: WidgetId,
        content: Content,
        place: Place,
        rect: Rect,
        area: &Area,
    ) -> WidgetId {
        let id = preferred_id.max(self.board.fresh_id());
        let widget = Widget {
            id,
            place: place.moved_to(rect, area),
            content,
        };
        self.commit(|layout| layout.widgets.push(widget));
        id
    }

    pub(crate) fn add(&self, kind: Kind, place: Place, area: &Area) -> WidgetId {
        let rect = match place {
            Place::Grid { size, .. } => {
                let others = self.layout().obstacles_except(None, area);
                let extent = size.extent();
                first_vacant(extent, &others, area).unwrap_or_else(|| {
                    vacant(area.place_extent(extent, Spot::CENTER), &others, area)
                })
            }
            Place::Free(frame) => area.frame_rect(frame),
        };
        self.insert(self.board.fresh_id(), Content::new(kind), place, rect, area)
    }

    pub(super) fn duplicate(&self, widget: WidgetId, area: &Area) -> Option<WidgetId> {
        let layout = self.layout();
        let original = layout.get(widget)?.clone();
        let rect = original.rect(area);
        let rect = match original.place {
            Place::Grid { .. } => {
                let others = layout.obstacles_except(None, area);
                vacant(
                    rect.translate(Point::new(rect.width() + GAP, 0.0)),
                    &others,
                    area,
                )
            }
            Place::Free(_) => area.hold(rect.translate(Point::new(0.0, -(rect.height() + GAP)))),
        };
        Some(self.insert(
            self.board.fresh_id(),
            original.content,
            original.place,
            rect,
            area,
        ))
    }

    pub(crate) fn resize(&self, widget: WidgetId, size: Size, area: &Area) {
        let layout = self.layout();
        let Some(shown) = layout.get(widget).filter(|shown| shown.kind().fits(size)) else {
            return;
        };
        let rect = shown.rect(area);
        let others = layout.obstacles_except(Some(widget), area);
        let extent = size.extent();
        let grown = Rect::new(rect.min_x(), rect.min_y(), extent.width, extent.height);
        let rect = vacant(grown, &others, area);
        self.commit(|layout| {
            if let Some(resized) = layout.get_mut(widget) {
                resized.place = Place::Grid {
                    size,
                    spot: area.spot_of(rect),
                };
            }
        });
    }

    pub(super) fn restyle(&self, widget: WidgetId, content: Content) {
        self.commit(|layout| {
            if let Some(styled) = layout.get_mut(widget)
                && styled.kind() == content.kind()
            {
                styled.content = content;
            }
        });
    }

    pub(crate) fn remove(&self, widget: WidgetId) {
        self.commit(|layout| {
            layout.remove(widget);
        });
    }

    pub(crate) fn clear(&self) {
        self.commit(|layout| layout.widgets.clear());
    }

    pub(crate) fn undo(&self) {
        let step = self.history.undo(|wallpaper| self.board.layout(wallpaper));
        self.restore(step);
    }

    pub(crate) fn redo(&self) {
        let step = self.history.redo(|wallpaper| self.board.layout(wallpaper));
        self.restore(step);
    }

    fn restore(&self, step: Option<(Option<String>, Layout)>) {
        let Some((wallpaper, layout)) = step else {
            return;
        };
        self.board
            .change(wallpaper.as_deref(), |current| *current = layout);
        if self.board.showing() != wallpaper {
            let id = wallpaper.unwrap_or_else(|| UNSET.to_owned());
            self.seam
                .notify(appearance::write(appearance::WALLPAPER, id));
        }
    }

    fn continuing(&self, widget: WidgetId, gesture: Gesture, edit: impl FnOnce(&mut Layout)) {
        let wallpaper = self.board.showing();
        let before = self.board.layout(wallpaper.as_deref());
        if self.board.change(wallpaper.as_deref(), edit) {
            self.history
                .record_continuing(widget, gesture, (wallpaper, before));
        }
    }

    fn commit(&self, edit: impl FnOnce(&mut Layout)) {
        let wallpaper = self.board.showing();
        let before = self.board.layout(wallpaper.as_deref());
        if self.board.change(wallpaper.as_deref(), edit) {
            self.history.record((wallpaper, before));
        }
    }
}
