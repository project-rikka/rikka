use rikka_app::prelude::*;
use rikka_ui::{DragActions, DragIcon, DragStart, Offer, motion};
use video_editor_project::TransitionKind;

use super::{MIME, TransitionPreviews, offered};
use crate::editor::VideoEditor;
use crate::wording;

const WIDTH: f32 = 132.0;
const PICTURE: f32 = 74.0;
const NAME: f32 = 11.5;
const NAME_LINE: f32 = 18.0;
const NAME_GAP: f32 = 2.0;
const EDGE: f32 = 1.0;
const HOVERED: f32 = 2.0;
const HOVER: &str = "hover";
const PICTURED: &str = "pictured";
const PILL: Size = Size::new(150.0, 28.0);

#[derive(Debug)]
pub(super) struct Tile {
    pub(super) kind: TransitionKind,
    pub(super) transition_previews: TransitionPreviews,
    pub(super) ready: bool,
}

#[derive(Debug, Default)]
pub(super) struct PointerState {
    hovering: bool,
    painted: bool,
}

impl Tile {
    fn picture_rect(bounds: Rect) -> Rect {
        Rect::new(bounds.x(), bounds.y(), bounds.width(), PICTURE)
    }

    fn enter(&self, state: &mut PointerState, ctx: &mut EventCtx<'_>) {
        state.hovering = true;
        self.transition_previews.play(Some(self.kind));
        let kind = self.kind;
        ctx.run(move |editor: &mut VideoEditor| editor.start_transition_preview(Some(kind)));
        ctx.request_paint();
    }

    fn leave(&self, state: &mut PointerState, ctx: &mut EventCtx<'_>) {
        if !state.hovering {
            return;
        }
        state.hovering = false;
        self.transition_previews.play(None);
        ctx.run(|editor: &mut VideoEditor| editor.start_transition_preview(None));
        ctx.request_paint();
    }
}

fn lifted(kind: TransitionKind, theme: &Theme, grip: Point) -> DragStart {
    let name = wording::transition_kind(kind).to_string();
    let icon = DragIcon::new(
        PILL,
        Point::new(grip.x.min(PILL.width), PILL.height / 2.0),
        theme.clone(),
        move || {
            container(text(name.clone()).no_wrap())
                .padding(Inset::xy(Space::SNUG, Space::TIGHT))
                .background(palette().accent.scale_alpha(0.85))
                .radius(Corner::Detail)
                .size(PILL.width, PILL.height)
                .build()
        },
    );
    let offer = Offer::new().with(MIME, offered(kind));
    DragStart::new(offer, icon).actions(DragActions::COPY)
}

impl Widget for Tile {
    type State = PointerState;

    fn paint(&self, state: &mut PointerState, ctx: &mut PaintCtx<'_>) {
        let palette = ctx.palette();
        let bounds = ctx.bounds();
        let hovered = ctx.hovered();
        let picture = Tile::picture_rect(bounds);
        ctx.draw_quad(
            Quad::new(picture)
                .fill(palette.surface_variant)
                .radius(Corner::Detail),
        );
        let source = self.transition_previews.picture(self.kind);
        if !state.painted {
            state.painted = true;
            ctx.jump(PICTURED, f32::from(u8::from(source.is_some())));
        }
        let pictured = ctx.progress(PICTURED, source.is_some(), motion::ARRIVAL, motion::ARRIVAL);
        if let Some(source) = source {
            ctx.with_opacity(pictured, |ctx| {
                ctx.clipped(picture, |ctx| ctx.draw_image(picture, source))
            });
        }
        let hover = ctx.progress(HOVER, hovered, motion::HOVER, motion::HOVER);
        let width = EDGE + (HOVERED - EDGE) * hover;
        let edge = palette.outline.mix(palette.accent, hover);
        ctx.draw_quad(
            Quad::new(picture)
                .stroke(width, edge)
                .radius(Corner::Detail),
        );
        let ink = match self.ready {
            true => palette.text,
            false => palette.text_muted.mix(palette.text, hover),
        };
        let name = wording::transition_kind(self.kind).to_string();
        let line = Rect::new(
            bounds.x(),
            picture.max_y() + NAME_GAP,
            bounds.width(),
            NAME_LINE,
        );
        ctx.draw_text(line, TextRun::new(name, NAME).no_wrap().ellipsized(), ink);
        if hovered || state.hovering {
            ctx.request_frame();
        }
    }

    fn event(&self, state: &mut PointerState, event: &Event, ctx: &mut EventCtx<'_>) {
        match event {
            Event::PointerEntered => self.enter(state, ctx),
            Event::PointerExited => self.leave(state, ctx),
            Event::PointerPressed {
                button: PointerButton::Primary,
                ..
            } => ctx.keep_focus(),
            _ => {}
        }
    }

    fn cursor(&self, _state: &Self::State, _bounds: Rect, _point: Point) -> Option<CursorShape> {
        Some(CursorShape::Grab)
    }

    fn behavior(&self, _state: &PointerState) -> Behavior {
        Behavior::TRACKS_HOVER
    }

    fn same(&self, other: &Tile) -> bool {
        self.kind == other.kind
            && self.ready == other.ready
            && self.transition_previews.same(&other.transition_previews)
    }
}

impl View for Tile {
    fn build(self) -> Element {
        let kind = self.kind;
        let ready = self.ready;
        let stopped = self.transition_previews.clone();
        let finished = self.transition_previews.clone();
        let face = Element::new(self).size(WIDTH, PICTURE + NAME_GAP + NAME_LINE);
        let source = drag_source(face, move |theme: &Theme, grip: Point| {
            Some(lifted(kind, theme, grip))
        })
        .on_lift(move |editor: &mut VideoEditor| {
            stopped.play(None);
            editor.start_transition_preview(None);
        });
        match ready {
            true => source
                .on_press(move |editor: &mut VideoEditor| {
                    finished.play(None);
                    editor.transit(kind);
                })
                .build(),
            false => source.build(),
        }
    }
}
