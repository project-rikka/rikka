//! The title bar the desktop window manager draws into a frame a program extends
//! over its window: where its buttons are and what color each pixel has.

use crate::geometry::{Point, Rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Minimize,
    Maximize,
    Close,
}

/// The buttons beside the close button, and whether each of them can be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sizing {
    pub can_minimize: bool,
    pub can_maximize: bool,
}

/// Buttons of one width each, side by side, the close button last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Buttons {
    pub area: Rect,
    pub sizing: Option<Sizing>,
    pub is_maximized: bool,
}

/// The frame behind whatever a program lets show of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bar {
    pub buttons: Option<Buttons>,
    pub hovered: Option<Button>,
    pub is_dark: bool,
    /// Dots per inch.
    pub dots: u16,
}

struct Colors {
    bar: u32,
    glyph: u32,
    disabled: u32,
    hovered: u32,
}

const LIGHT: Colors = Colors {
    bar: 0x00f3_f3f3,
    glyph: 0x001a_1a1a,
    disabled: 0x00a0_a0a0,
    hovered: 0x00e5_e5e5,
};
const DARK: Colors = Colors {
    bar: 0x0020_2020,
    glyph: 0x00ff_ffff,
    disabled: 0x006a_6a6a,
    hovered: 0x002d_2d2d,
};
const CLOSING: u32 = 0x00c4_2b1c;
const CLOSING_GLYPH: u32 = 0x00ff_ffff;
const OPAQUE: u32 = 0xff00_0000;
const GLYPH_SIDE: f32 = 10.0;

impl Buttons {
    fn order(&self) -> &'static [Button] {
        match self.sizing {
            Some(_) => &[Button::Minimize, Button::Maximize, Button::Close],
            None => &[Button::Close],
        }
    }

    fn is_usable(&self, button: Button) -> bool {
        match (button, self.sizing) {
            (Button::Close, _) => true,
            (Button::Minimize, Some(sizing)) => sizing.can_minimize,
            (Button::Maximize, Some(sizing)) => sizing.can_maximize,
            (_, None) => false,
        }
    }

    fn slot(&self, at: Point) -> Option<(Button, Rect)> {
        let order = self.order();
        let width = self.area.width() / order.len() as i32;
        if !self.area.contains(at) || width <= 0 {
            return None;
        }
        let index = ((at.x - self.area.left) / width).min(order.len() as i32 - 1);
        let left = self.area.left + index * width;
        let button = order[index as usize];
        let rect = Rect::new(left, self.area.top, left + width, self.area.bottom);
        Some((button, rect))
    }

    /// The button a person reaches at a point of the window.
    #[must_use]
    pub fn at(&self, at: Point) -> Option<Button> {
        let (button, _) = self.slot(at)?;
        self.is_usable(button).then_some(button)
    }
}

impl Bar {
    /// The opaque color of a pixel of the window, over what stands behind the
    /// whole frame, or over the color of the bar when nothing does.
    #[must_use]
    pub fn color(&self, at: Point, behind: u32) -> u32 {
        let colors = if self.is_dark { DARK } else { LIGHT };
        let behind = if behind == 0 {
            colors.bar | OPAQUE
        } else {
            behind
        };
        let Some(buttons) = &self.buttons else {
            return behind;
        };
        let Some((button, slot)) = buttons.slot(at) else {
            return behind;
        };
        let is_usable = buttons.is_usable(button);
        let is_hovered = is_usable && self.hovered == Some(button);
        let (ground, ink) = match (is_hovered, button) {
            (true, Button::Close) => (CLOSING | OPAQUE, CLOSING_GLYPH),
            (true, _) => (colors.hovered | OPAQUE, colors.glyph),
            (false, _) if is_usable => (behind, colors.glyph),
            (false, _) => (behind, colors.disabled),
        };
        let share = coverage(button, buttons.is_maximized, slot, at, self.dots);
        mix(ground, ink | OPAQUE, share)
    }
}

fn mix(ground: u32, ink: u32, share: u32) -> u32 {
    let sums = ground.to_le_bytes().into_iter().zip(ink.to_le_bytes());
    let mut mixed = [0; 4];
    for (mixed, (ground, ink)) in mixed.iter_mut().zip(sums) {
        *mixed = ((u32::from(ground) * (255 - share) + u32::from(ink) * share + 127) / 255) as u8;
    }
    u32::from_le_bytes(mixed)
}

type Spot = (f32, f32);
type Line = (Spot, Spot);

fn distance(point: Spot, from: Spot, to: Spot) -> f32 {
    let (along_x, along_y) = (to.0 - from.0, to.1 - from.1);
    let length = along_x * along_x + along_y * along_y;
    let part = if length > 0.0 {
        (((point.0 - from.0) * along_x + (point.1 - from.1) * along_y) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (point.0 - from.0 - part * along_x).hypot(point.1 - from.1 - part * along_y)
}

fn coverage(button: Button, is_maximized: bool, slot: Rect, at: Point, dots: u16) -> u32 {
    let scale = f32::from(dots) / 96.0;
    let side = (GLYPH_SIDE * scale).round();
    let stroke = scale.floor().max(1.0);
    let left = (slot.left as f32 + (slot.width() as f32 - side) / 2.0).floor() + stroke / 2.0;
    let top = (slot.top as f32 + (slot.height() as f32 - side) / 2.0).floor() + stroke / 2.0;
    let (right, bottom) = (left + side - stroke, top + side - stroke);
    let middle = ((top + bottom) / 2.0).floor() + 0.5;
    let point = (at.x as f32 + 0.5, at.y as f32 + 0.5);
    let square = |[left, top, right, bottom]: [f32; 4]| {
        [
            ((left, top), (right, top)),
            ((right, top), (right, bottom)),
            ((right, bottom), (left, bottom)),
            ((left, bottom), (left, top)),
        ]
    };
    let nearest = |lines: &[Line]| {
        let distances = lines.iter().map(|(from, to)| distance(point, *from, *to));
        distances.fold(f32::INFINITY, f32::min)
    };
    let away = match button {
        Button::Minimize => nearest(&[((left, middle), (right, middle))]),
        Button::Maximize if is_maximized => {
            let shift = 2.0 * scale.max(1.0);
            let front = square([left, top + shift, right - shift, bottom]);
            let back = [
                ((left + shift, top + shift), (left + shift, top)),
                ((left + shift, top), (right, top)),
                ((right, top), (right, bottom - shift)),
                ((right, bottom - shift), (right - shift, bottom - shift)),
            ];
            nearest(&front).min(nearest(&back))
        }
        Button::Maximize => nearest(&square([left, top, right, bottom])),
        Button::Close => nearest(&[
            ((left, top), (right, bottom)),
            ((left, bottom), (right, top)),
        ]),
    };
    ((stroke / 2.0 + 0.5 - away).clamp(0.0, 1.0) * 255.0).round() as u32
}
