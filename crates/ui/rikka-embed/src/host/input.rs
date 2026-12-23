use std::time::Duration;

use rikka_compositor_geometry::{Logical, Point};
use rikka_compositor_reactor::Timestamp;
use rikka_compositor_seat::{
    Axis, AxisMotion, Button, CursorImage, CursorShape as SeatShape, Focus, InputDevice, Key,
    KeySource, KeyboardFocus, Motion, RelativeMotion, seat,
};
use rikka_compositor_shell::PopupId;
use rikka_compositor_types::{AxisSource, Gesture as SeatGesture, Press};
use rikka_types::{CursorShape, Gesture, GesturePhase, ResizeEdge};

use crate::host::Host;
use crate::order::{PointerOrder, Scroll};

const DEVICE: InputDevice = InputDevice(0);
const NOTCH_LENGTH: f64 = 15.0;
const NOTCH_V120: f64 = 120.0;

#[derive(Debug, Default)]
pub(super) struct Input {
    pub(super) popups: Vec<PopupId>,
    pub(super) grabbing: Vec<PopupId>,
    pub(super) cursor: CursorImage,
    pub(super) locked: bool,
    focused: bool,
    held: Vec<u32>,
}

impl Host {
    pub(super) fn hit(&self, at: Point<f64, Logical>) -> Option<Focus> {
        self.roots.iter().rev().find_map(|root| {
            let within = at - root.at.to_f64();
            let (surface, local) = self.surfaces.surface_under(root.surface, within)?;
            Some((!root.blocked).then(|| Focus::new(surface, at - local)))
        })?
    }

    pub(super) fn point(&mut self, order: PointerOrder) {
        let (person, time) = (self.seat, now());
        match order {
            PointerOrder::Moved(to) => {
                let proposed = self.fit.within(to);
                let location = seat(self, person).constrain(proposed);
                let under = self.hit(location);
                seat(self, person).motion(Motion {
                    location,
                    under,
                    time,
                });
            }
            PointerOrder::Left => {
                let location = self.pointer_location();
                seat(self, person).motion(Motion {
                    location,
                    under: None,
                    time,
                });
            }
            PointerOrder::Travelled(by) => {
                let delta = self.fit.within(by);
                seat(self, person).relative_motion(RelativeMotion {
                    delta,
                    unaccelerated: delta,
                    time,
                });
            }
            PointerOrder::Pressed(code) => {
                self.raise_under_pointer();
                seat(self, person).button(Button {
                    code,
                    press: Press::Pressed,
                    time,
                });
            }
            PointerOrder::Released(code) => {
                seat(self, person).button(Button {
                    code,
                    press: Press::Released,
                    time,
                });
            }
            PointerOrder::Scrolled(scroll) => seat(self, person).axis(axis(scroll, time)),
            PointerOrder::Gestured(gesture) => {
                seat(self, person).gesture(translated(gesture, time));
            }
        }
        seat(self, person).frame();
    }

    fn pointer_location(&self) -> Point<f64, Logical> {
        self.seats
            .get(self.seat)
            .map_or_else(Point::zero, |seat| seat.pointer().location())
    }

    fn raise_under_pointer(&mut self) {
        if !self.input.grabbing.is_empty() {
            return;
        }
        if let Some(focus) = self.hit(self.pointer_location()) {
            self.raise_surface(focus.surface);
        }
    }

    pub(super) fn set_focused(&mut self, focused: bool) {
        self.input.focused = focused;
        if !focused {
            for code in std::mem::take(&mut self.input.held) {
                self.press_key(code, Press::Released);
            }
        }
        self.refocus();
    }

    pub(super) fn refocus(&mut self) {
        let popup = self
            .input
            .grabbing
            .last()
            .and_then(|popup| self.shell.popup(*popup))
            .map(|state| state.surface());
        let target = self
            .input
            .focused
            .then(|| popup.or_else(|| self.front_surface()))
            .flatten();
        let person = self.seat;
        seat(self, person).set_keyboard_focus(target.map(KeyboardFocus::Surface));
    }

    pub(super) fn key(&mut self, code: u32, pressed: bool) {
        let held = self.input.held.contains(&code);
        if held == pressed {
            return;
        }
        match pressed {
            true => self.input.held.push(code),
            false => self.input.held.retain(|held| *held != code),
        }
        self.press_key(
            code,
            match pressed {
                true => Press::Pressed,
                false => Press::Released,
            },
        );
    }

    fn press_key(&mut self, code: u32, press: Press) {
        let person = self.seat;
        seat(self, person).key(Key {
            code,
            press,
            time: now(),
            source: KeySource::Device(DEVICE),
        });
    }
}

fn now() -> Duration {
    Timestamp::now().as_monotonic()
}

fn axis(scroll: Scroll, time: Duration) -> Axis {
    let along = |x: f32, y: f32, motion: fn(f64) -> AxisMotion| {
        (motion(f64::from(x)), motion(f64::from(y)))
    };
    let (source, (horizontal, vertical)) = match scroll {
        Scroll::Notches(by) => (AxisSource::Wheel, along(by.x, by.y, notches)),
        Scroll::Glide(by) => (AxisSource::Finger, along(by.x, by.y, glide)),
        Scroll::Rest => (AxisSource::Finger, (rest(), rest())),
    };
    Axis {
        source: Some(source),
        horizontal,
        vertical,
        ..Axis::new(time)
    }
}

fn notches(turns: f64) -> AxisMotion {
    AxisMotion {
        value: turns * NOTCH_LENGTH,
        v120: (turns != 0.0).then(|| (turns * NOTCH_V120).round() as i32),
        ..AxisMotion::default()
    }
}

fn glide(by: f64) -> AxisMotion {
    AxisMotion {
        value: by,
        ..AxisMotion::default()
    }
}

fn rest() -> AxisMotion {
    AxisMotion {
        stopped: true,
        ..AxisMotion::default()
    }
}

fn translated(gesture: Gesture, time: Duration) -> SeatGesture {
    let moved = |by: rikka_types::Point| Point::new(f64::from(by.x), f64::from(by.y));
    match gesture {
        Gesture::Swipe {
            phase,
            fingers,
            delta,
        } => match phase {
            GesturePhase::Began => SeatGesture::SwipeBegin { fingers, time },
            GesturePhase::Moved => SeatGesture::SwipeUpdate {
                delta: moved(delta),
                time,
            },
            GesturePhase::Ended | GesturePhase::Cancelled => SeatGesture::SwipeEnd {
                cancelled: phase == GesturePhase::Cancelled,
                time,
            },
        },
        Gesture::Pinch {
            phase,
            fingers,
            delta,
            scale,
            rotation,
        } => match phase {
            GesturePhase::Began => SeatGesture::PinchBegin { fingers, time },
            GesturePhase::Moved => SeatGesture::PinchUpdate {
                delta: moved(delta),
                scale: f64::from(scale),
                rotation: f64::from(rotation),
                time,
            },
            GesturePhase::Ended | GesturePhase::Cancelled => SeatGesture::PinchEnd {
                cancelled: phase == GesturePhase::Cancelled,
                time,
            },
        },
        Gesture::Hold { phase, fingers } => match phase {
            GesturePhase::Began | GesturePhase::Moved => SeatGesture::HoldBegin { fingers, time },
            GesturePhase::Ended | GesturePhase::Cancelled => SeatGesture::HoldEnd {
                cancelled: phase == GesturePhase::Cancelled,
                time,
            },
        },
    }
}

pub(super) fn shape(named: SeatShape) -> CursorShape {
    match named {
        SeatShape::Default => CursorShape::Default,
        SeatShape::ContextMenu => CursorShape::ContextMenu,
        SeatShape::Help => CursorShape::Help,
        SeatShape::Pointer => CursorShape::Pointer,
        SeatShape::Progress => CursorShape::Progress,
        SeatShape::Wait => CursorShape::Wait,
        SeatShape::Cell => CursorShape::Cell,
        SeatShape::Crosshair => CursorShape::Crosshair,
        SeatShape::Text => CursorShape::Text,
        SeatShape::VerticalText => CursorShape::VerticalText,
        SeatShape::Alias => CursorShape::Alias,
        SeatShape::Copy | SeatShape::DndAsk => CursorShape::Copy,
        SeatShape::Move => CursorShape::Move,
        SeatShape::NoDrop => CursorShape::NoDrop,
        SeatShape::NotAllowed => CursorShape::NotAllowed,
        SeatShape::Grab => CursorShape::Grab,
        SeatShape::Grabbing => CursorShape::Grabbing,
        SeatShape::EResize => CursorShape::Resize(ResizeEdge::Right),
        SeatShape::NResize => CursorShape::Resize(ResizeEdge::Top),
        SeatShape::NeResize => CursorShape::Resize(ResizeEdge::TopRight),
        SeatShape::NwResize => CursorShape::Resize(ResizeEdge::TopLeft),
        SeatShape::SResize => CursorShape::Resize(ResizeEdge::Bottom),
        SeatShape::SeResize => CursorShape::Resize(ResizeEdge::BottomRight),
        SeatShape::SwResize => CursorShape::Resize(ResizeEdge::BottomLeft),
        SeatShape::WResize => CursorShape::Resize(ResizeEdge::Left),
        SeatShape::EwResize => CursorShape::ResizeEastWest,
        SeatShape::NsResize => CursorShape::ResizeNorthSouth,
        SeatShape::NeswResize => CursorShape::ResizeNorthEastSouthWest,
        SeatShape::NwseResize => CursorShape::ResizeNorthWestSouthEast,
        SeatShape::ColResize => CursorShape::ResizeColumn,
        SeatShape::RowResize => CursorShape::ResizeRow,
        SeatShape::AllScroll | SeatShape::AllResize => CursorShape::AllScroll,
        SeatShape::ZoomIn => CursorShape::ZoomIn,
        SeatShape::ZoomOut => CursorShape::ZoomOut,
    }
}
