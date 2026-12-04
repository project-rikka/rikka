use rikka_theme::Theme;
use rikka_types::{Color, Rect, RoundedRect};
use rikka_ui::{
    Action, Align, Behavior, Element, Env, Event, EventCtx, Inset, IntoHandler, Justify, Layout,
    Length, PaintCtx, Quad, Style, Styled, View, Widget, motion,
};

use crate::control::ControlSize;
use crate::controls::press::Press;
use crate::controls::ripple::Ripple;
use crate::controls::spinner::spinner;

const PRESS_SCALE: f32 = 0.96;
const PRESS_ROUNDING: f32 = 0.6;

const BORDER: f32 = 1.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonVariant {
    #[default]
    Primary,
    Secondary,
    Ghost,
    Danger,
}

#[must_use]
pub struct Button {
    child: Element,
    face: Face,
    press: Action,
    loading: bool,
    focusless: bool,
    style: Style,
}

pub fn button(child: impl View) -> Button {
    Button {
        child: child.build(),
        face: Face::new(ButtonVariant::default()),
        press: Action::default(),
        loading: false,
        focusless: false,
        style: Style::default(),
    }
}

struct Skin {
    fill: Color,
    border: Option<Color>,
    foreground: Color,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Face {
    pub(crate) variant: ButtonVariant,
    pub(crate) size: ControlSize,
    pub(crate) enabled: bool,
    pub(crate) icon_only: bool,
}

impl Face {
    pub(crate) fn new(variant: ButtonVariant) -> Self {
        Self {
            variant,
            size: ControlSize::default(),
            enabled: true,
            icon_only: false,
        }
    }

    pub(crate) fn layout(&self, trailing: f32, style: &Style) -> Layout {
        let height = self.size.height();
        let padding = match self.icon_only {
            true => 0.0,
            false => self.size.padding_x(),
        };
        let width = match self.icon_only {
            true => Length::px(height),
            false => Length::HUG,
        };
        Layout::row()
            .align_items(Align::Center)
            .justify(Justify::Center)
            .gap_exact(self.size.gap(), 0.0)
            .padding(Inset::exact(0.0, padding + trailing, 0.0, padding))
            .size(width, Length::px(height))
            .fixed()
            .with(style)
    }

    pub(crate) fn surroundings(&self, inert: bool, env: &mut Env) {
        let theme = rikka_ui::theme();
        env.text_color = self.skin(&theme, inert).foreground;
        env.font_size = self.size.font_size(&theme);
    }

    pub(crate) fn foreground(&self, theme: &Theme, inert: bool) -> Color {
        self.skin(theme, inert).foreground
    }

    pub(crate) fn paint(
        &self,
        ctx: &mut PaintCtx<'_>,
        press: &Press,
        ripple: &mut Ripple,
        active: bool,
        inert: bool,
    ) {
        let skin = self.skin(ctx.theme(), inert);
        let down = active && press.is_down();

        let fill = ctx.animate_curve("fill", skin.fill, motion::COLOR);
        let release = if down { motion::HOVER } else { motion::MORPH };
        let scale = ctx.animate_curve("scale", if down { PRESS_SCALE } else { 1.0 }, release);
        let resting = self.size.radius();
        let radius = ctx.animate_curve(
            "radius",
            if down {
                resting * PRESS_ROUNDING
            } else {
                resting
            },
            release,
        );

        let rect = Rect::from_center(ctx.bounds().center(), ctx.bounds().size * scale);
        let mut quad = Quad::new(rect).fill(fill).radius(radius);
        if let Some(border) = skin.border {
            quad = quad.stroke(BORDER, border);
        }
        ctx.draw_quad(quad);

        ripple.paint(ctx, press, RoundedRect::new(rect, radius), active);
    }

    fn skin(&self, theme: &Theme, inert: bool) -> Skin {
        let palette = &theme.palette();
        let mut skin = match self.variant {
            ButtonVariant::Primary => Skin {
                fill: palette.accent,
                border: None,
                foreground: palette.on_accent,
            },
            ButtonVariant::Secondary => Skin {
                fill: palette.surface,
                border: Some(palette.outline),
                foreground: palette.text,
            },
            ButtonVariant::Ghost => Skin {
                fill: Color::TRANSPARENT,
                border: None,
                foreground: palette.text,
            },
            ButtonVariant::Danger => Skin {
                fill: palette.danger,
                border: None,
                foreground: palette.on_danger,
            },
        };
        let inert = inert || !self.enabled;
        skin.fill = theme.dim(skin.fill, inert);
        skin.border = skin.border.map(|color| theme.dim(color, inert));
        skin.foreground = theme.dim(skin.foreground, inert);
        skin
    }
}

macro_rules! face_methods {
    () => {
        pub fn variant(mut self, variant: $crate::ButtonVariant) -> Self {
            self.face.variant = variant;
            self
        }

        pub fn primary(self) -> Self {
            self.variant($crate::ButtonVariant::Primary)
        }

        pub fn secondary(self) -> Self {
            self.variant($crate::ButtonVariant::Secondary)
        }

        pub fn ghost(self) -> Self {
            self.variant($crate::ButtonVariant::Ghost)
        }

        pub fn danger(self) -> Self {
            self.variant($crate::ButtonVariant::Danger)
        }

        pub fn control_size(mut self, size: $crate::ControlSize) -> Self {
            self.face.size = size;
            self
        }

        pub fn small(self) -> Self {
            self.control_size($crate::ControlSize::Small)
        }

        pub fn large(self) -> Self {
            self.control_size($crate::ControlSize::Large)
        }

        pub fn enabled(mut self, enabled: bool) -> Self {
            self.face.enabled = enabled;
            self
        }

        pub fn icon_only(mut self) -> Self {
            self.face.icon_only = true;
            self
        }

        pub fn focusless(mut self) -> Self {
            self.focusless = true;
            self
        }
    };
}

pub(crate) use face_methods;

impl Button {
    face_methods!();

    pub fn on_press<Marker>(mut self, press: impl IntoHandler<(), (), Marker>) -> Self {
        self.press = Action::new(press);
        self
    }

    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    fn is_active(&self) -> bool {
        self.press.active(self.face.enabled && !self.loading)
    }
}

#[derive(Debug, Default)]
#[doc(hidden)]
pub struct ButtonState {
    press: Press,
    ripple: Ripple,
}

impl Widget for Button {
    type State = ButtonState;

    fn layout(&self) -> Layout {
        self.face.layout(0.0, &self.style)
    }

    fn surroundings(&self, env: &mut Env) {
        self.face.surroundings(self.loading, env);
    }

    fn paint(&self, state: &mut ButtonState, ctx: &mut PaintCtx<'_>) {
        self.face.paint(
            ctx,
            &state.press,
            &mut state.ripple,
            self.is_active(),
            self.loading,
        );
    }

    fn event(&self, state: &mut ButtonState, event: &Event, ctx: &mut EventCtx<'_>) {
        state.press.set_declines_focus(self.focusless);
        if state.press.update(event, self.is_active(), ctx) {
            ctx.act(&self.press, ());
        }
    }

    fn behavior(&self, _state: &Self::State) -> Behavior {
        Behavior::TRACKS_HOVER
            | Behavior::FOCUSABLE.when(self.press.active(self.face.enabled) && !self.focusless)
    }

    fn same(&self, other: &Self) -> bool {
        self.face == other.face
            && self.press == other.press
            && self.loading == other.loading
            && self.focusless == other.focusless
            && self.style == other.style
    }
}

impl std::fmt::Debug for Button {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Button")
            .field("variant", &self.face.variant)
            .field("size", &self.face.size)
            .finish_non_exhaustive()
    }
}

impl View for Button {
    fn build(mut self) -> Element {
        let child = std::mem::replace(&mut self.child, Element::empty());
        let spinner = self
            .loading
            .then(|| spinner().extent(Length::px(self.face.size.icon_size())));
        Element::with_children(self, vec![spinner.build(), child])
    }
}

impl Styled for Button {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}
