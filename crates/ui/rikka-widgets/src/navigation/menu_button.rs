use rikka_symbols::MaterialSymbol;
use rikka_text::IconSpec;
use rikka_types::{Key, Point, PointerButton, Rect, Size};
use rikka_ui::{
    Action, Behavior, Element, Env, Event, EventCtx, IntoHandler, Layout, PaintCtx, Quad, Style,
    Styled, View, Widget, motion,
};

use crate::controls::button::{ButtonVariant, Face, face_methods};
use crate::controls::press::Press;
use crate::controls::ripple::Ripple;
use crate::fade_in::fade_in;
use crate::navigation::menu::{Activation, ContextMenu, DropAlign, MenuItem};

const CHEVRON_TRAVEL: f32 = 0.4;

const TURN: &str = "menu-button.turn";

#[must_use]
pub struct MenuButton {
    child: Option<Element>,
    face: Face,
    items: Action<(), Vec<MenuItem>>,
    align: DropAlign,
    indicator: Option<bool>,
    focusless: bool,
    style: Style,
}

pub fn menu_button<Marker>(
    face: impl View,
    items: impl IntoHandler<(), Vec<MenuItem>, Marker>,
) -> MenuButton {
    MenuButton {
        child: Some(face.build()),
        face: Face::new(ButtonVariant::Secondary),
        items: Action::new(items),
        align: DropAlign::Start,
        indicator: None,
        focusless: false,
        style: Style::default(),
    }
}

impl MenuButton {
    face_methods!();

    pub fn align_end(mut self) -> Self {
        self.align = DropAlign::End;
        self
    }

    pub fn indicator(mut self, indicator: bool) -> Self {
        self.indicator = Some(indicator);
        self
    }

    fn shows_indicator(&self) -> bool {
        self.indicator.unwrap_or(!self.face.icon_only)
    }

    fn chevron(&self) -> f32 {
        self.face.size.icon_size()
    }

    fn open(&self, state: &mut MenuButtonState, activation: Activation, ctx: &mut EventCtx<'_>) {
        ctx.set_handled();
        let items = ctx.answer(&self.items, ()).unwrap_or_default();
        state.menu.drop_down(items, self.align, activation, ctx);
        ctx.request_paint();
    }

    fn paint_chevron(&self, ctx: &mut PaintCtx<'_>, open: bool) {
        let bounds = ctx.bounds();
        let side = self.chevron();
        let center = Point::new(
            bounds.max_x() - self.face.size.padding_x() - side / 2.0,
            bounds.center().y,
        );
        let ink = self.face.foreground(ctx.theme(), false);
        let turn = ctx.animate_curve(TURN, if open { 1.0 } else { 0.0 }, motion::MORPH);
        let travel = side * CHEVRON_TRAVEL;
        for (glyph, alpha, offset) in [
            (MaterialSymbol::EXPAND_MORE, 1.0 - turn, turn * travel),
            (MaterialSymbol::EXPAND_LESS, turn, (turn - 1.0) * travel),
        ] {
            if alpha <= 0.0 {
                continue;
            }
            ctx.draw_icon(
                Rect::from_center(
                    Point::new(center.x, center.y + offset),
                    Size::new(side, side),
                ),
                IconSpec::new(glyph.codepoint(), side),
                ink.scale_alpha(alpha),
            );
        }
    }
}

#[derive(Debug, Default)]
#[doc(hidden)]
pub struct MenuButtonState {
    menu: ContextMenu,
    press: Press,
    ripple: Ripple,
}

impl Widget for MenuButton {
    type State = MenuButtonState;

    fn layout(&self) -> Layout {
        let trailing = match self.shows_indicator() {
            true => self.face.size.gap() + self.chevron(),
            false => 0.0,
        };
        self.face.layout(trailing, &self.style)
    }

    fn surroundings(&self, env: &mut Env) {
        self.face.surroundings(false, env);
    }

    fn paint(&self, state: &mut MenuButtonState, ctx: &mut PaintCtx<'_>) {
        let open = state.menu.is_open();
        self.face.paint(
            ctx,
            &state.press,
            &mut state.ripple,
            self.face.enabled,
            false,
        );
        let held = ctx.theme().press_layer();
        if let Some(layer) = fade_in(ctx, "held", open.then_some(held), motion::HOVER) {
            ctx.draw_quad(
                Quad::new(ctx.bounds())
                    .fill(layer)
                    .radius(self.face.size.radius()),
            );
        }
        if self.shows_indicator() {
            self.paint_chevron(ctx, open);
        }
        state.menu.paint(ctx);
    }

    fn event(&self, state: &mut MenuButtonState, event: &Event, ctx: &mut EventCtx<'_>) {
        let open = state.menu.is_open();
        if state.menu.event(event, ctx) {
            if open && !state.menu.is_open() {
                if !self.focusless {
                    ctx.return_focus();
                }
                ctx.request_paint();
            }
            return;
        }
        if !self.face.enabled {
            return;
        }
        if self.focusless && matches!(event, Event::PointerPressed { .. }) {
            ctx.keep_focus();
        }
        match *event {
            Event::PointerPressed {
                button: PointerButton::Primary,
                position,
                ..
            } if ctx.bounds().contains(position) => self.open(state, Activation::Pointer, ctx),
            Event::KeyPressed {
                key: Key::Enter | Key::Space | Key::ArrowDown,
                ..
            } if ctx.focused() => self.open(state, Activation::Keyboard, ctx),
            _ => {}
        }
    }

    fn behavior(&self, _state: &MenuButtonState) -> Behavior {
        Behavior::TRACKS_HOVER | Behavior::FOCUSABLE.when(self.face.enabled && !self.focusless)
    }
}

impl std::fmt::Debug for MenuButton {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MenuButton")
            .field("variant", &self.face.variant)
            .field("size", &self.face.size)
            .finish_non_exhaustive()
    }
}

impl View for MenuButton {
    fn build(mut self) -> Element {
        let children = self.child.take().into_iter().collect();
        Element::with_children(self, children)
    }
}

impl Styled for MenuButton {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}
