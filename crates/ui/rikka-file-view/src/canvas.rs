use rikka_types::{Point, Rect, Size};
use rikka_ui::{
    Behavior, Command, Event, EventCtx, ImageSource, Key, PaintCtx, PointerButton, Quad,
    RoundedRect, Sprite, Widget, motion, palette,
};
use rikka_widgets::{PanZoom, Zoom};

use crate::picture::{Drawn, PROXY_SIDE, Proxy};
use crate::view::FileView;

const GLIDE: &str = "canvas.glide";
const STEP: f32 = 1.25;
const MIN: f32 = 0.02;
const MAX: f32 = 16.0;

const VECTOR_EXACT: f32 = 2048.0;
const VECTOR_MOST: f32 = 4096.0;
const VECTOR_COARSE: f32 = 1024.0;

#[derive(Debug)]
pub(crate) struct Canvas {
    pub(crate) drawn: Drawn,
    pub(crate) zoom: Zoom,
}

#[derive(Debug)]
pub(crate) struct CanvasState {
    pan_zoom: PanZoom,
    grab: Option<Point>,
    applied: Option<Zoom>,
    drawn: Option<Rect>,
    gliding: bool,
}

impl Default for CanvasState {
    fn default() -> CanvasState {
        CanvasState {
            pan_zoom: PanZoom::new(MIN, MAX),
            grab: None,
            applied: None,
            drawn: None,
            gliding: false,
        }
    }
}

impl Widget for Canvas {
    type State = CanvasState;

    fn paint(&self, state: &mut CanvasState, ctx: &mut PaintCtx<'_>) {
        let bounds = ctx.bounds();
        state.pan_zoom.meet(bounds.size);
        let extent = self.drawn.extent;
        let extent = Size::new(extent.width as f32, extent.height as f32);
        if state.pan_zoom.show(extent) {
            state.applied = None;
        }
        let revisiting = state.applied.is_some();
        if state.applied != Some(self.zoom) {
            state.applied = Some(self.zoom);
            state.pan_zoom.reset(self.zoom);
            if let Some(was) = state.drawn.filter(|_| revisiting) {
                ctx.jump(GLIDE, was);
                state.gliding = true;
            }
        }

        ctx.draw_quad(Quad::new(bounds).fill(palette().background));
        let mut placed = state.pan_zoom.placed();
        if state.gliding {
            let target = placed;
            placed = ctx.animate_curve(GLIDE, target, motion::GLIDE);
            state.gliding = placed != target;
        }
        state.drawn = Some(placed);
        let picture = Rect::from_origin_size(placed.origin + bounds.origin, placed.size);
        let sprite = self.sprite(picture, ctx.scale());
        ctx.clipped(RoundedRect::new(bounds, 0.0), |ctx| {
            if let Some(sprite) = sprite {
                ctx.draw_sprite(sprite);
            }
        });
    }

    fn event(&self, state: &mut CanvasState, event: &Event, ctx: &mut EventCtx<'_>) {
        match *event {
            Event::PointerPressed {
                position,
                button: PointerButton::Primary,
                ..
            } => {
                ctx.request_focus();
                state.gliding = false;
                state.grab = Some(position);
                ctx.capture_pointer();
            }
            Event::PointerMoved(position) => {
                let Some(previous) = state.grab else {
                    return;
                };
                state.grab = Some(position);
                let fitted = state.pan_zoom.is_fitted();
                state
                    .pan_zoom
                    .pan(Point::new(position.x - previous.x, position.y - previous.y));
                if fitted {
                    let zoom = state.pan_zoom.zoom();
                    state.applied = Some(zoom);
                    zoomed(ctx, zoom);
                }
                ctx.request_paint();
            }
            Event::PointerReleased {
                button: PointerButton::Primary,
                ..
            } => {
                state.grab = None;
                ctx.release_pointer();
            }
            Event::Scroll {
                position, delta, ..
            } => {
                let anchor = position - ctx.bounds().origin;
                rescale(state, ctx, STEP.powf(delta.zoom()), Some(anchor));
            }
            Event::KeyPressed { key, modifiers, .. }
                if !modifiers.control && !modifiers.alt && !modifiers.logo =>
            {
                self.pressed(state, ctx, key);
            }
            Event::Command(command) => self.commanded(state, ctx, command),
            _ => {}
        }
    }

    fn behavior(&self, _state: &Self::State) -> Behavior {
        Behavior::FOCUSABLE | Behavior::AUTOFOCUS
    }
}

impl Canvas {
    fn sprite(&self, picture: Rect, scale: f32) -> Option<Sprite> {
        let Drawn {
            source,
            proxy,
            previous,
            ..
        } = &self.drawn;
        let on_screen = Size::new(picture.width() * scale, picture.height() * scale);
        let over = |source: &ImageSource, below: Option<&ImageSource>| {
            let sprite = Sprite::new(picture, source.clone());
            match below {
                Some(below) => sprite.placeholder(below.clone()),
                None => sprite,
            }
        };
        match proxy {
            Proxy::Unneeded => Some(over(source, previous.as_ref())),
            Proxy::Making if on_screen.width > PROXY_SIDE as f32 => {
                Some(over(source, previous.as_ref()))
            }
            Proxy::Making => previous.as_ref().map(|previous| over(previous, None)),
            Proxy::Made {
                source: proxy,
                width,
            } if *width as f32 >= on_screen.width => Some(over(proxy, previous.as_ref())),
            Proxy::Made { source: proxy, .. } => Some(over(source, Some(proxy))),
            Proxy::Vector => {
                let below = match previous {
                    Some(previous) => sharp(previous, on_screen),
                    None => source
                        .clone()
                        .rastered_for(within(on_screen, VECTOR_COARSE)),
                };
                Some(over(&sharp(source, on_screen), Some(&below)))
            }
        }
    }

    fn pressed(&self, state: &mut CanvasState, ctx: &mut EventCtx<'_>, key: Key) {
        match key {
            Key::Char('+' | '=') => self.commanded(state, ctx, Command::ZoomIn),
            Key::Char('-' | '_') => self.commanded(state, ctx, Command::ZoomOut),
            Key::Char('1') => zoomed(ctx, Zoom::Scale(1.0)),
            Key::Char('0' | 'f' | 'F') => zoomed(ctx, Zoom::Fit),
            _ => return,
        }
        ctx.set_handled();
    }

    fn commanded(&self, state: &mut CanvasState, ctx: &mut EventCtx<'_>, command: Command) {
        match command {
            Command::ZoomIn => rescale(state, ctx, STEP, None),
            Command::ZoomOut => rescale(state, ctx, 1.0 / STEP, None),
            Command::ZoomReset => zoomed(ctx, Zoom::Fit),
            _ => return,
        }
        ctx.set_handled();
    }
}

fn rescale(state: &mut CanvasState, ctx: &mut EventCtx<'_>, factor: f32, anchor: Option<Point>) {
    state.gliding = false;
    if !state.pan_zoom.zoom_by(factor, anchor) {
        return;
    }
    let zoom = state.pan_zoom.zoom();
    state.applied = Some(zoom);
    zoomed(ctx, zoom);
}

fn zoomed(ctx: &mut EventCtx<'_>, zoom: Zoom) {
    ctx.run(move |view: &mut FileView| view.on_picture(|picture| picture.zoomed(zoom)));
}

fn sharp(source: &ImageSource, on_screen: Size) -> ImageSource {
    let longest = on_screen.width.max(on_screen.height);
    source.clone().rastered_for(match longest <= VECTOR_EXACT {
        true => on_screen,
        false => within(on_screen, VECTOR_MOST),
    })
}

fn within(size: Size, longest: f32) -> Size {
    let factor = longest / size.width.max(size.height).max(1.0);
    Size::new(size.width * factor, size.height * factor)
}
