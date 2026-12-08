use rikka_symbols::MaterialSymbol;
use rikka_text::IconSpec;
use rikka_theme::Theme;
use rikka_types::{Color, Key, Modifiers, Point, PointerButton, Rect, Size};
use rikka_ui::text::{Label, TextDocument, TextRun};
use rikka_ui::{
    Action, Align, Behavior, Command, Element, Env, Event, EventCtx, Inset, IntoHandler, Justify,
    Layout, Length, PaintCtx, Style, Styled, Tooltip, View, Widget, motion, tr,
};

use crate::control::ControlSize;
use crate::navigation::menu::MenuItem;
use crate::text::editing::{Editing, EditingState, Options, Room};
use crate::text::field::{self, FieldMood};

#[must_use]
pub struct TextField {
    editing: Editing,
    trailing: Option<Element>,
    size: ControlSize,
    error: bool,
    enabled: bool,
    autofocus: bool,
    claims_focus: bool,
    plain: bool,
    searching: bool,
    font_size: Option<f32>,
    placeholder_color: Option<Color>,
    caret_color: Option<Color>,
    style: Style,
}

const CLEAR: &str = "text-field.clear";

pub fn text_field(document: &TextDocument) -> TextField {
    TextField {
        editing: Editing::new(document, Options::field()),
        trailing: None,
        size: ControlSize::default(),
        error: false,
        enabled: true,
        autofocus: false,
        claims_focus: false,
        plain: false,
        searching: false,
        font_size: None,
        placeholder_color: None,
        caret_color: None,
        style: Style::default(),
    }
}

pub fn search_field(document: &TextDocument) -> TextField {
    let mut field = text_field(document).placeholder(tr!("widgets.search.placeholder"));
    field.searching = true;
    field
}

impl TextField {
    pub fn placeholder(mut self, placeholder: impl Into<Label>) -> Self {
        self.editing.placeholder = Some(placeholder.into());
        self
    }

    pub fn trailing(mut self, trailing: impl View) -> Self {
        self.trailing = Some(trailing.build());
        self
    }

    pub fn control_size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    pub fn max_len(mut self, max: usize) -> Self {
        self.editing.options.max_len = Some(max);
        self
    }

    pub fn on_change<Marker>(mut self, on_change: impl IntoHandler<(), (), Marker>) -> Self {
        self.editing.on_change = Action::new(on_change);
        self
    }

    pub fn on_submit<Marker>(mut self, on_submit: impl IntoHandler<(), (), Marker>) -> Self {
        self.editing.on_submit = Action::new(on_submit);
        self
    }

    pub fn on_blur<Marker>(mut self, on_blur: impl IntoHandler<(), (), Marker>) -> Self {
        self.editing.on_blur = Action::new(on_blur);
        self
    }

    pub fn on_key<Marker>(
        mut self,
        on_key: impl IntoHandler<(Key, Modifiers), bool, Marker>,
    ) -> Self {
        self.editing.on_key = Action::new(on_key);
        self
    }

    pub fn on_command<Marker>(
        mut self,
        on_command: impl IntoHandler<(Command,), bool, Marker>,
    ) -> Self {
        self.editing.on_command = Action::new(on_command);
        self
    }

    pub fn context_items<Marker>(
        mut self,
        items: impl IntoHandler<(), Vec<MenuItem>, Marker>,
    ) -> Self {
        self.editing.context_items = Action::new(items);
        self
    }

    pub fn error(mut self, error: bool) -> Self {
        self.error = error;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self.editing.options.editable = enabled;
        self
    }

    pub fn font_size(mut self, size: f32) -> Self {
        self.font_size = Some(size);
        self
    }

    pub fn placeholder_color(mut self, color: Color) -> Self {
        self.placeholder_color = Some(color);
        self
    }

    pub fn caret_color(mut self, color: Color) -> Self {
        self.caret_color = Some(color);
        self
    }

    pub fn plain(mut self, plain: bool) -> Self {
        self.plain = plain;
        self
    }

    pub fn secret(mut self, secret: bool) -> Self {
        self.editing.options.secret = secret;
        self
    }

    pub fn leaves_arrows(mut self, leaves_arrows: bool) -> Self {
        self.editing.options.leaves_arrows = leaves_arrows;
        self
    }

    pub fn autofocus(mut self, autofocus: bool) -> Self {
        self.autofocus = autofocus;
        self
    }

    pub fn claims_focus(mut self, claims_focus: bool) -> Self {
        self.claims_focus = claims_focus;
        self
    }

    fn padding(&self) -> f32 {
        self.size.text_inset()
    }

    fn glyph(&self) -> f32 {
        self.size.icon_size()
    }

    fn left(&self) -> f32 {
        match self.searching {
            true => self.padding() + self.glyph() + self.size.gap(),
            false => self.padding(),
        }
    }

    fn clear_room(&self) -> f32 {
        match self.searching {
            true => self.glyph() + self.size.gap(),
            false => 0.0,
        }
    }

    fn clear_rect(&self, bounds: Rect, trailing: Option<Rect>) -> Rect {
        let end = match trailing {
            Some(rect) => rect.min_x() - self.size.gap(),
            None => bounds.max_x() - self.padding(),
        };
        let side = self.size.height() * 0.7;
        Rect::from_center(
            Point::new(end - self.glyph() / 2.0, bounds.center().y),
            Size::new(side, side),
        )
    }

    fn clears(&self) -> bool {
        self.searching && self.enabled && !self.editing.document.is_empty()
    }

    fn clear(&self, ctx: &mut EventCtx<'_>) {
        self.editing.document.clear();
        self.editing.changed(ctx);
        ctx.request_focus();
        ctx.set_handled();
    }

    fn paint_search(&self, state: &mut TextFieldState, ctx: &mut PaintCtx<'_>, hint: Rect) {
        let palette = ctx.theme().palette();
        let bounds = ctx.bounds();
        let glyph = self.glyph();
        let muted = ctx.theme().dim(palette.text_muted, !self.enabled);
        ctx.draw_icon(
            Rect::from_center(
                Point::new(bounds.x() + self.padding() + glyph / 2.0, bounds.center().y),
                Size::new(glyph, glyph),
            ),
            IconSpec::new(MaterialSymbol::SEARCH.codepoint(), glyph),
            muted,
        );
        state.clear = Rect::new(
            hint.x() - bounds.x(),
            hint.y() - bounds.y(),
            hint.width(),
            hint.height(),
        );
        let shown = ctx.progress(CLEAR, self.clears(), motion::POP, motion::POP_OUT);
        let hovered = state.over_clear && self.clears();
        ctx.popped(shown, hint.center(), |ctx| {
            let layer = ctx.animate_curve(
                (CLEAR, "layer"),
                match hovered {
                    true => ctx.theme().hover_layer(),
                    false => ctx.theme().hover_layer().with_alpha(0.0),
                },
                motion::HOVER,
            );
            ctx.draw_circle(hint.center(), hint.width(), layer);
            ctx.draw_icon(
                Rect::from_center(hint.center(), Size::new(glyph, glyph)),
                IconSpec::new(MaterialSymbol::CLOSE.codepoint(), glyph),
                muted,
            );
        });
    }

    fn searched(&self, state: &mut TextFieldState, event: &Event, ctx: &mut EventCtx<'_>) -> bool {
        let clear = Rect::new(
            ctx.bounds().x() + state.clear.x(),
            ctx.bounds().y() + state.clear.y(),
            state.clear.width(),
            state.clear.height(),
        );
        match *event {
            Event::PointerMoved(at) => {
                let over = clear.contains(at);
                if state.over_clear != over {
                    state.over_clear = over;
                    ctx.request_paint();
                }
                false
            }
            Event::PointerExited if state.over_clear => {
                state.over_clear = false;
                ctx.request_paint();
                false
            }
            Event::PointerPressed {
                button: PointerButton::Primary,
                position,
                ..
            } if self.clears() && clear.contains(position) => {
                self.clear(ctx);
                true
            }
            Event::KeyPressed {
                key: Key::Escape,
                modifiers,
                ..
            } if modifiers == Modifiers::NONE
                && ctx.focused()
                && self.clears()
                && self.editing.document.content().preedit().is_empty() =>
            {
                if ctx.answer(&self.editing.on_key, (Key::Escape, modifiers)) != Some(true) {
                    self.clear(ctx);
                }
                ctx.set_handled();
                true
            }
            _ => false,
        }
    }

    fn text_size(&self, theme: &Theme) -> f32 {
        self.font_size.unwrap_or_else(|| self.size.font_size(theme))
    }

    fn template(&self, ctx: &mut PaintCtx<'_>) -> TextRun {
        let theme = ctx.theme();
        TextRun::new("", self.text_size(theme)).no_wrap()
    }

    fn right(&self, bounds: Rect, trailing: Option<Rect>) -> f32 {
        let end = match trailing {
            Some(rect) => (bounds.max_x() - rect.min_x() + self.size.gap()).max(0.0),
            None => self.padding(),
        };
        end + self.clear_room()
    }
}

#[derive(Debug, Default)]
#[doc(hidden)]
pub struct TextFieldState {
    editing: EditingState,
    clear: Rect,
    over_clear: bool,
}

impl Widget for TextField {
    type State = TextFieldState;

    fn layout(&self) -> Layout {
        Layout::row()
            .align_items(Align::Center)
            .justify(Justify::End)
            .padding(Inset::xy(self.padding(), 0.0))
            .size(Length::FILL, Length::px(self.size.height()))
            .fixed()
            .with(&self.style)
    }

    fn surroundings(&self, env: &mut Env) {
        let theme = rikka_ui::theme();
        env.font_size = self.text_size(&theme);
        if !self.enabled {
            env.text_color = theme.disabled(theme.palette().text);
        }
    }

    fn behavior(&self, _state: &Self::State) -> Behavior {
        Behavior::CLIPS
            | Behavior::TRACKS_HOVER
            | Behavior::FOCUSABLE.when(self.enabled)
            | Behavior::AUTOFOCUS.when(self.autofocus)
            | Behavior::TAKES_FOCUS.when(self.claims_focus)
    }

    fn paint(&self, state: &mut TextFieldState, ctx: &mut PaintCtx<'_>) {
        let palette = ctx.theme().palette();
        let focused = ctx.focused();
        let hovered = ctx.hovered();
        let bounds = ctx.bounds();

        let radius = self.size.radius();
        let hint = self
            .placeholder_color
            .unwrap_or_else(|| ctx.theme().disabled(palette.text_muted));
        if !self.plain {
            let mood = FieldMood {
                enabled: self.enabled,
                attentive: focused,
                hovered,
                invalid: self.error,
            };
            field::paint_frame(ctx, bounds, radius, mood);
        }

        let trailing = ctx.child_rect(0);
        if self.searching {
            let hint = self.clear_rect(bounds, trailing);
            self.paint_search(state, ctx, hint);
        }

        let template = self.template(ctx);
        let room = Room {
            bounds,
            left: self.left(),
            right: self.right(bounds, trailing),
            top: field::text_top(ctx, bounds, template.line_height),
            ink: ctx.env().text_color,
            hint,
            caret: self.caret_color.unwrap_or(palette.accent),
        };
        self.editing.paint(&mut state.editing, ctx, room, &template);
    }

    fn event(&self, state: &mut TextFieldState, event: &Event, ctx: &mut EventCtx<'_>) {
        if !self.enabled {
            return;
        }
        if self.searching && self.searched(state, event, ctx) {
            return;
        }
        self.editing.event(&mut state.editing, event, ctx);
    }

    fn tooltip_at(
        &self,
        state: &TextFieldState,
        bounds: Rect,
        point: Point,
    ) -> Option<(Tooltip, Rect)> {
        let clear = Rect::new(
            bounds.x() + state.clear.x(),
            bounds.y() + state.clear.y(),
            state.clear.width(),
            state.clear.height(),
        );
        (self.clears() && clear.contains(point))
            .then(|| (Tooltip::new(tr!("widgets.search.clear")), clear))
    }

    fn caret(&self, state: &TextFieldState) -> Option<Rect> {
        self.editing
            .composes()
            .then(|| state.editing.caret_within())
            .flatten()
    }

    fn relocated(&self, state: &mut TextFieldState, by: Point) {
        state.editing.relocated(by);
    }

    fn same(&self, other: &Self) -> bool {
        self.editing.looks_like(&other.editing)
            && self.size == other.size
            && self.error == other.error
            && self.enabled == other.enabled
            && self.autofocus == other.autofocus
            && self.claims_focus == other.claims_focus
            && self.plain == other.plain
            && self.searching == other.searching
            && self.font_size == other.font_size
            && self.placeholder_color == other.placeholder_color
            && self.caret_color == other.caret_color
            && self.style == other.style
    }
}

impl std::fmt::Debug for TextField {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextField")
            .field("document", &self.editing.document)
            .field("secret", &self.editing.is_secret())
            .finish_non_exhaustive()
    }
}

impl View for TextField {
    fn build(mut self) -> Element {
        let children = self.trailing.take().into_iter().collect();
        Element::with_children(self, children)
    }
}

impl Styled for TextField {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}
