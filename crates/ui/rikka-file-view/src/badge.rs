use std::rc::Rc;

use rikka_types::Color;
use rikka_ui::{
    Behavior, Event, EventCtx, IconGlyph, Key, MaterialSymbol, Modifiers, PaintCtx, PointerButton,
    Widget, motion, palette,
};

use crate::player::Player;
use crate::view::FileView;

const SHOWN: &str = "badge.shown";
const SKIP: f32 = 5.0;
const VOLUME_STEP: f32 = 0.05;

const BADGE: f32 = 84.0;
const GLYPH: f32 = 40.0;
const RESTING_GLYPH: f32 = 96.0;
const BADGE_ALPHA: f32 = 0.55;
const RESTING_ALPHA: f32 = 0.35;

#[derive(Debug)]
pub(crate) struct Badge {
    pub(crate) resting: Option<MaterialSymbol>,
    pub(crate) player: Rc<dyn Player>,
}

impl Widget for Badge {
    type State = ();

    fn paint(&self, (): &mut (), ctx: &mut PaintCtx<'_>) {
        let bounds = ctx.bounds();
        let palette = palette();

        if let Some(resting) = self.resting {
            ctx.draw_icon(
                bounds,
                IconGlyph::from(resting).spec(RESTING_GLYPH),
                palette.text_muted.with_alpha(RESTING_ALPHA),
            );
        }
        let target = match self.player.is_playing() {
            true => 0.0_f32,
            false => 1.0,
        };
        let shown = ctx.animate_curve(SHOWN, target, motion::GLIDE);
        ctx.popped(shown, bounds.center(), |ctx| {
            ctx.draw_circle(bounds.center(), BADGE, Color::BLACK.with_alpha(BADGE_ALPHA));
            ctx.draw_icon(
                bounds,
                IconGlyph::from(MaterialSymbol::PLAY_ARROW).spec(GLYPH),
                Color::WHITE,
            );
        });
    }

    fn event(&self, (): &mut (), event: &Event, ctx: &mut EventCtx<'_>) {
        match *event {
            Event::PointerPressed {
                button: PointerButton::Primary,
                ..
            } => {
                ctx.request_focus();
                ctx.run(|view: &mut FileView| view.play_pause());
            }
            Event::KeyPressed { key, modifiers, .. } if modifiers == Modifiers::NONE => {
                match key {
                    Key::Space | Key::Enter => ctx.run(|view: &mut FileView| view.play_pause()),
                    Key::ArrowLeft => ctx.run(|view: &mut FileView| view.skip(-SKIP)),
                    Key::ArrowRight => ctx.run(|view: &mut FileView| view.skip(SKIP)),
                    Key::ArrowUp => ctx.run(|view: &mut FileView| view.nudge_volume(VOLUME_STEP)),
                    Key::ArrowDown => {
                        ctx.run(|view: &mut FileView| view.nudge_volume(-VOLUME_STEP))
                    }
                    _ => return,
                };
                ctx.set_handled();
            }
            _ => {}
        }
    }

    fn behavior(&self, _state: &Self::State) -> Behavior {
        Behavior::FOCUSABLE | Behavior::AUTOFOCUS
    }
}
