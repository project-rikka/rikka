use std::sync::Arc;

use rikka_types::{Gradient, Point};

use crate::motion;
use crate::paint::{Ink, MeasureSpec, PaintCtx};
use crate::style::{Layout, Style};
use crate::text::odometer::{Counting, Odometer};
use crate::text::{Label, TextLayout, TextRun, TextShadow, TextStyle, TextStyled};
use crate::view::{Env, Widget};

#[derive(Widget)]
#[widget(crate = "crate")]
pub struct Text {
    #[debug]
    content: Label,
    text_style: TextStyle,
    gradient: Option<Box<Gradient>>,
    shadow: Option<TextShadow>,
    counting: Option<Counting>,
    #[style]
    style: Style,
}

pub fn text(content: impl Into<Label>) -> Text {
    Text {
        content: content.into(),
        text_style: TextStyle::default(),
        gradient: None,
        shadow: None,
        counting: None,
        style: Style::default(),
    }
}

impl Text {
    #[must_use]
    pub fn gradient(mut self, gradient: Gradient) -> Self {
        self.gradient = Some(Box::new(gradient));
        self
    }

    #[must_use]
    pub fn shadow(mut self, shadow: TextShadow) -> Self {
        self.shadow = Some(shadow);
        self
    }

    #[must_use]
    pub fn odometer(mut self, counting: Counting) -> Self {
        self.counting = Some(counting);
        self
    }

    fn run(&self, env: &Env) -> TextRun {
        self.text_style
            .run_in(self.content.clone(), env)
            .ellipsized()
    }

    fn laid(&self, ctx: &PaintCtx<'_>) -> (TextRun, Arc<TextLayout>) {
        let bounds = ctx.bounds();
        ctx.measured_text(bounds).unwrap_or_else(|| {
            let run = self.run(ctx.env());
            let laid = ctx.text_layout(&run, bounds.width());
            (run, laid)
        })
    }

    fn ink(&self, ctx: &mut PaintCtx<'_>) -> Ink {
        match self.gradient.as_deref().copied() {
            Some(gradient) => Ink::Gradient(gradient),
            None => {
                let target = self.text_style.fill(ctx.theme(), ctx.env());
                Ink::Solid(ctx.animate_curve("color", target, motion::COLOR))
            }
        }
    }
}

impl Widget for Text {
    type State = Option<Box<Odometer>>;

    fn layout(&self) -> Layout {
        Layout::DEFAULT.with(&self.style)
    }

    fn measure(&self) -> Option<MeasureSpec> {
        let env = &crate::ambient::env();
        Some(MeasureSpec::text(self.run(env)))
    }

    fn paint(&self, state: &mut Self::State, ctx: &mut PaintCtx<'_>) {
        let ink = self.ink(ctx);
        let (run, laid) = self.laid(ctx);
        let layers = self
            .shadow
            .map(|shadow| (Ink::Solid(shadow.color), shadow.offset))
            .into_iter()
            .chain([(ink, Point::ZERO)]);
        let Some(counting) = self.counting else {
            let bounds = ctx.bounds();
            for (ink, offset) in layers {
                ctx.draw_laid_text(bounds.translate(offset), run.clone(), laid.clone(), ink);
            }
            return;
        };
        let odometer = state.get_or_insert_default();
        odometer.show(ctx, run, laid, counting);
        for (ink, offset) in layers {
            odometer.draw(ctx, ink, offset);
        }
    }

    fn same(&self, other: &Self) -> bool {
        self.content == other.content
            && self.text_style == other.text_style
            && self.gradient == other.gradient
            && self.shadow == other.shadow
            && self.counting == other.counting
            && self.style == other.style
    }
}

impl TextStyled for Text {
    fn text_style_mut(&mut self) -> &mut TextStyle {
        &mut self.text_style
    }
}
