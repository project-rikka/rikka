use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ade_computer::Frame;
use rikka_app::prelude::*;
use rikka_input::Chord;
use rikka_ui::{Feed, ImageSource, ImportedBuffer};

use crate::project::act::act;
use crate::project::machine_input::MachineInput;

#[derive(Clone, Debug, Default)]
pub(crate) struct Canvas {
    shared: ImportedBuffer,
    copied: Feed,
    copies: Arc<AtomicBool>,
    lit: Arc<AtomicBool>,
}

impl Canvas {
    pub(super) fn show(&self, frame: Frame) -> bool {
        let copies = matches!(frame, Frame::Pixels { .. });
        match frame {
            Frame::Shared(frame) => {
                self.shared.keep_hidden(true);
                self.shared.show(frame);
            }
            Frame::Pixels {
                width,
                height,
                rgba,
            } => self.copied.show(width, height, rgba),
        }
        self.copies.store(copies, Ordering::Release);
        !self.lit.swap(true, Ordering::AcqRel)
    }

    pub(super) fn darken(&self) {
        self.lit.store(false, Ordering::Release);
        self.shared.keep_hidden(false);
    }

    fn source(&self) -> ImageSource {
        match self.copies.load(Ordering::Acquire) {
            true => ImageSource::Feed(self.copied.clone()),
            false => ImageSource::Imported(self.shared.clone()),
        }
    }
}

pub(super) struct Live {
    canvas: Canvas,
    shot: (u32, u32),
    taking: bool,
}

impl Live {
    pub(super) fn new(canvas: Canvas, shot: (u32, u32), taking: bool) -> Live {
        Live {
            canvas,
            shot,
            taking,
        }
    }

    fn screen(&self, bounds: Rect) -> Option<Rect> {
        let shown = self.canvas.source().natural_size()?;
        let (width, height) = (shown.width, shown.height);
        if width <= 0.0 || height <= 0.0 || bounds.width() <= 0.0 || bounds.height() <= 0.0 {
            return None;
        }

        let scale = (bounds.width() / width).min(bounds.height() / height);
        let (across, down) = (width * scale, height * scale);
        Some(Rect::new(
            bounds.x() + (bounds.width() - across) / 2.0,
            bounds.y() + (bounds.height() - down) / 2.0,
            across,
            down,
        ))
    }

    fn place(&self, bounds: Rect, at: Point) -> Option<(u32, u32)> {
        let (place, on) = self.nearest(bounds, at)?;
        on.then_some(place)
    }

    fn edged(&self, bounds: Rect, at: Point) -> Option<(u32, u32)> {
        Some(self.nearest(bounds, at)?.0)
    }

    fn nearest(&self, bounds: Rect, at: Point) -> Option<((u32, u32), bool)> {
        let screen = self.screen(bounds)?;
        let across = (at.x - screen.x()) / screen.width();
        let down = (at.y - screen.y()) / screen.height();
        let on = (0.0..1.0).contains(&across) && (0.0..1.0).contains(&down);
        Some((
            (
                measured(across.clamp(0.0, 1.0), self.shot.0),
                measured(down.clamp(0.0, 1.0), self.shot.1),
            ),
            on,
        ))
    }
}

#[derive(Default)]
pub(super) struct Driving {
    at: Option<(u32, u32)>,
    pressed: Vec<PointerButton>,
}

impl Widget for Live {
    type State = Driving;

    fn paint(&self, _state: &mut Driving, ctx: &mut PaintCtx<'_>) {
        let bounds = ctx.bounds();
        let Some(screen) = self.screen(bounds) else {
            return;
        };

        ctx.draw_image(screen, self.canvas.source());
        ctx.draw_quad(
            Quad::new(screen)
                .radius(Corner::Item)
                .stroke(1.0, palette().outline),
        );
    }

    fn event(&self, state: &mut Driving, event: &Event, ctx: &mut EventCtx<'_>) {
        let bounds = ctx.bounds();

        if let Event::PointerReleased {
            position, button, ..
        } = event
        {
            let held = state.pressed.len();
            state.pressed.retain(|pressed| pressed != button);
            if state.pressed.is_empty() {
                ctx.release_pointer();
            }
            if state.pressed.len() == held {
                return;
            }
            let Some(at) = self.edged(bounds, *position) else {
                return;
            };
            state.at = Some(at);
            ctx.set_handled();
            forward_input(
                ctx,
                MachineInput::PointerRelease {
                    button: *button,
                    at,
                },
            );
            return;
        }

        if matches!(event, Event::PointerCancelled) {
            let released = std::mem::take(&mut state.pressed);
            if let Some(at) = state.at {
                for button in released {
                    forward_input(ctx, MachineInput::PointerRelease { button, at });
                }
            }
            return;
        }

        if !self.taking {
            return;
        }

        match event {
            Event::PointerMoved(at) => {
                let Some(at) = self.place(bounds, *at) else {
                    return;
                };
                if state.at.replace(at) == Some(at) {
                    return;
                }
                forward_input(ctx, MachineInput::PointerMove(at.0, at.1));
            }

            Event::PointerPressed {
                position,
                button,
                modifiers,
            } => {
                let Some(at) = self.place(bounds, *position) else {
                    return;
                };
                ctx.capture_pointer();
                ctx.request_focus();
                ctx.set_handled();
                state.at = Some(at);
                if !state.pressed.contains(button) {
                    state.pressed.push(*button);
                }
                forward_input(
                    ctx,
                    MachineInput::PointerPress {
                        button: *button,
                        at,
                        modifiers: *modifiers,
                    },
                );
            }

            Event::Scroll {
                position, delta, ..
            } => {
                let Some(at) = self.place(bounds, *position) else {
                    return;
                };
                ctx.set_handled();
                forward_input(
                    ctx,
                    MachineInput::Scroll {
                        at,
                        across: f64::from(delta.offset().x / SCROLL_LINE),
                        down: f64::from(delta.offset().y / SCROLL_LINE),
                    },
                );
            }

            Event::KeyPressed { key, modifiers, .. } => {
                ctx.set_handled();
                forward_input(ctx, MachineInput::Key(Chord::new(*modifiers, *key)));
            }

            Event::Commit(text) => {
                ctx.set_handled();
                forward_input(ctx, MachineInput::Text(text.clone()));
            }

            _ => {}
        }
    }

    fn cursor(&self, _state: &Self::State, _bounds: Rect, _point: Point) -> Option<CursorShape> {
        self.taking.then_some(CursorShape::Crosshair)
    }

    fn behavior(&self, _state: &Self::State) -> Behavior {
        Behavior::FOCUSABLE.when(self.taking)
    }
}

fn forward_input(ctx: &mut EventCtx<'_>, input: MachineInput) {
    ctx.run(act(move |project| project.forward_input(input.clone())));
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a fraction inside 0..1 over a length that is already a u32"
)]
fn measured(fraction: f32, length: u32) -> u32 {
    ((fraction * length as f32) as u32).min(length.saturating_sub(1))
}
