use rikka_compositor_geometry::{Logical, Point, Rect, Size};
use rikka_compositor_tiling::Edges;
use rikka_theme::caption;
use rikka_types::ResizeEdge;

use crate::button::Button;
use crate::part::Part;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caption {
    size: Size<f64, Logical>,
    reach: f64,
    minimizable: bool,
    maximizable: bool,
    maximized: bool,
}

impl Caption {
    pub const BAR: i32 = caption::BAR as i32;

    pub const REACH: i32 = caption::RESIZE_REACH as i32;

    #[must_use]
    pub fn new(size: Size<i32, Logical>) -> Self {
        Self {
            size: size.to_f64(),
            reach: 0.0,
            minimizable: true,
            maximizable: true,
            maximized: false,
        }
    }

    #[must_use]
    pub fn with_reach(mut self, reach: i32) -> Self {
        self.reach = f64::from(reach.max(0));
        self
    }

    #[must_use]
    pub fn with_minimizable(mut self, minimizable: bool) -> Self {
        self.minimizable = minimizable;
        self
    }

    #[must_use]
    pub fn with_maximizable(mut self, maximizable: bool) -> Self {
        self.maximizable = maximizable;
        self
    }

    #[must_use]
    pub fn with_maximized(mut self, maximized: bool) -> Self {
        self.maximized = maximized;
        self
    }

    pub fn buttons(&self) -> impl Iterator<Item = (Button, Rect<f64, Logical>)> + '_ {
        let shown: [Option<Button>; 3] = [
            self.minimizable.then_some(Button::Minimize),
            self.maximizable.then_some(match self.maximized {
                true => Button::Restore,
                false => Button::Maximize,
            }),
            Some(Button::Close),
        ];
        let count = shown.iter().flatten().count();
        let width = f64::from(caption::BUTTON_WIDTH);
        let start = self.size.w - width * count as f64;
        shown
            .into_iter()
            .flatten()
            .enumerate()
            .map(move |(index, button)| {
                let rect = Rect::new(
                    Point::new(start + width * index as f64, 0.0),
                    Size::new(width, f64::from(caption::HEIGHT)),
                );
                (button, rect)
            })
    }

    #[must_use]
    pub fn bar(&self) -> Rect<f64, Logical> {
        Rect::from_size(Size::new(self.size.w, f64::from(caption::HEIGHT)))
    }

    #[must_use]
    pub fn separator(&self) -> Rect<f64, Logical> {
        Rect::new(
            Point::new(0.0, f64::from(caption::HEIGHT)),
            Size::new(self.size.w, f64::from(caption::SEPARATOR)),
        )
    }

    #[must_use]
    pub fn band(&self) -> Rect<f64, Logical> {
        Rect::from_size(Size::new(self.size.w, f64::from(Self::BAR)))
    }

    #[must_use]
    pub fn title(&self) -> Rect<f64, Logical> {
        let inset = f64::from(caption::TITLE_INSET);
        let buttons = self.buttons().count() as f64 * f64::from(caption::BUTTON_WIDTH);
        Rect::new(
            Point::new(inset, 0.0),
            Size::new(
                (self.size.w - inset * 2.0 - buttons).max(0.0),
                f64::from(caption::HEIGHT),
            ),
        )
    }

    #[must_use]
    pub fn part_at(&self, at: Point<f64, Logical>) -> Option<Part> {
        let bar = f64::from(Self::BAR);
        let inside = at.x >= 0.0 && at.x < self.size.w && at.y >= 0.0 && at.y < self.size.h;
        if inside && at.y >= bar {
            return None;
        }
        if let Some(edges) = self.edges_at(at) {
            return Some(Part::Edge(edges));
        }
        if !inside {
            return None;
        }
        self.buttons()
            .find(|(_, rect)| rect.contains(at))
            .map_or(Some(Part::Title), |(button, _)| Some(Part::Button(button)))
    }

    fn edges_at(&self, at: Point<f64, Logical>) -> Option<Edges> {
        if self.reach <= 0.0 {
            return None;
        }
        let reach = self.reach as f32;
        let reached = rikka_types::Rect::new(
            -reach,
            -reach,
            self.size.w as f32 + reach * 2.0,
            self.size.h as f32 + reach * 2.0,
        );
        ResizeEdge::near(
            reached,
            rikka_types::Point::new(at.x as f32, at.y as f32),
            reach + caption::RESIZE_BORDER,
            reach + caption::RESIZE_CORNER,
        )
        .map(Edges::from)
    }
}
