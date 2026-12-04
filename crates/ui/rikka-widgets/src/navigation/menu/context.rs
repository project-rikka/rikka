use rikka_theme::Theme;
use rikka_types::{Point, PointerButton, Rect, Size};
use rikka_ui::{Command, DropdownPlacement, Event, EventCtx, PaintCtx, drop_panel, point_panel};

use crate::control::ControlSize;
use crate::navigation::menu::{
    Activation, Cascade, Keyed, Kind, Laid, Listing, MenuItem, Panel, Pick, Pointed, Press, leaf,
    slide,
};

const SCOPE: &str = "context-menu";

const DROP_GAP: f32 = 4.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum DropAlign {
    #[default]
    Start,
    End,
}

#[derive(Clone, Copy, Debug)]
enum Origin {
    Point(Point),
    Under(Rect, DropAlign),
}

impl Default for Origin {
    fn default() -> Self {
        Origin::Point(Point::ZERO)
    }
}

#[derive(Debug, Default)]
pub struct ContextMenu {
    items: Vec<MenuItem>,
    origin: Origin,
    size: Size,
    open: bool,
    pick: Pick,
    swallowing: bool,
    cascade: Cascade,
}

enum Outcome {
    Kept,
    Changed,
    Close,
    Dismiss,
    Reopen,
    Choose(usize, usize),
    Slide(usize, usize, f32),
}

impl ContextMenu {
    pub fn open(
        &mut self,
        items: impl IntoIterator<Item = MenuItem>,
        at: Point,
        ctx: &mut EventCtx<'_>,
    ) {
        let origin = ctx.bounds().origin;
        let relative = Point::new(at.x - origin.x, at.y - origin.y);
        if self.show(items, Origin::Point(relative), ctx) {
            self.pick = Pick::held_from(at);
        }
    }

    pub fn open_by_keys(
        &mut self,
        items: impl IntoIterator<Item = MenuItem>,
        under: Option<Rect>,
        ctx: &mut EventCtx<'_>,
    ) {
        let at = under.map_or(Point::ZERO, |rect| Point::new(rect.x(), rect.max_y()));
        if self.show(items, Origin::Point(at), ctx) {
            self.highlight_first(ctx);
        }
    }

    pub(crate) fn drop_down(
        &mut self,
        items: impl IntoIterator<Item = MenuItem>,
        align: DropAlign,
        activation: Activation,
        ctx: &mut EventCtx<'_>,
    ) {
        let under = Rect::new(0.0, 0.0, ctx.bounds().width(), ctx.bounds().height());
        if !self.show(items, Origin::Under(under, align), ctx) {
            return;
        }
        match activation {
            Activation::Pointer => self.pick = Pick::held_from(ctx.bounds().center()),
            Activation::Keyboard => self.highlight_first(ctx),
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    fn highlight_first(&mut self, ctx: &EventCtx<'_>) {
        let dropped = self.placed(ctx.bounds().origin, ctx.viewport());
        let laid = lay(
            &self.items,
            &mut self.cascade,
            dropped,
            ctx.theme(),
            ctx.viewport(),
        );
        self.cascade.step(&laid, true);
    }

    fn close(&mut self, ctx: &mut EventCtx<'_>) {
        if !self.open {
            return;
        }
        self.fold();
        ctx.release_pointer();
        ctx.request_paint();
    }

    pub fn event(&mut self, event: &Event, ctx: &mut EventCtx<'_>) -> bool {
        if !self.open {
            return self.swallowed(event, ctx);
        }
        if let Event::FocusLost = event {
            self.close(ctx);
            return false;
        }
        match event {
            Event::PointerPressed { .. } => ctx.keep_focus(),
            Event::PointerReleased { .. }
            | Event::PointerCancelled
            | Event::PointerMoved(_)
            | Event::PointerExited
            | Event::Scroll { .. }
            | Event::KeyPressed { .. }
            | Event::Command(_) => {}
            _ => return false,
        }
        let dropped = self.placed(ctx.bounds().origin, ctx.viewport());
        let laid = lay(
            &self.items,
            &mut self.cascade,
            dropped,
            ctx.theme(),
            ctx.viewport(),
        );
        let outcome = match *event {
            Event::PointerMoved(to) => {
                self.pick.moved(to);
                pointed(&mut self.cascade, &laid, event)
            }
            Event::PointerPressed {
                button, position, ..
            } => {
                self.pick.cancel();
                let pressed = self.cascade.pointer(&laid, event);
                if Pick::arms(button)
                    && let Some(Pointed::Pressed(Press::Leaf { .. } | Press::Opened | Press::Inert)) =
                        pressed
                {
                    self.pick.press();
                }
                match pressed {
                    Some(Pointed::Pressed(Press::Away))
                        if button == PointerButton::Secondary
                            && ctx.bounds().contains(position) =>
                    {
                        Outcome::Reopen
                    }
                    Some(Pointed::Pressed(Press::Away)) => Outcome::Dismiss,
                    Some(Pointed::Pressed(Press::Opened | Press::Inert)) => Outcome::Changed,
                    Some(Pointed::Pressed(Press::Slide { level, row, value })) => {
                        Outcome::Slide(level, row, value)
                    }
                    _ => Outcome::Kept,
                }
            }
            Event::PointerReleased { .. } | Event::PointerCancelled
                if self.cascade.is_sliding() =>
            {
                pointed(&mut self.cascade, &laid, event)
            }
            Event::PointerReleased { position, .. } => {
                let chooses = self.pick.release();
                match self.cascade.press(&laid, position) {
                    Press::Leaf { level, row } if chooses => Outcome::Choose(level, row),
                    Press::Opened | Press::Inert | Press::Slide { .. } => Outcome::Changed,
                    Press::Leaf { .. } | Press::Away => Outcome::Kept,
                }
            }
            Event::KeyPressed { key, modifiers, .. }
                if Command::for_key(key, modifiers) == Some(Command::ContextMenu) =>
            {
                Outcome::Close
            }
            Event::KeyPressed { key, modifiers, .. } => {
                match self.cascade.key(&laid, key, modifiers) {
                    Keyed::Changed => Outcome::Changed,
                    Keyed::Choose { level, row } => Outcome::Choose(level, row),
                    Keyed::Slid { level, row, value } => Outcome::Slide(level, row, value),
                    Keyed::Close => Outcome::Close,
                    Keyed::Ignored | Keyed::Kept | Keyed::Aside { .. } => Outcome::Kept,
                }
            }
            Event::PointerExited | Event::Scroll { .. } => pointed(&mut self.cascade, &laid, event),
            Event::Command(_) | Event::PointerCancelled => Outcome::Kept,
            _ => return false,
        };
        match outcome {
            Outcome::Kept => {}
            Outcome::Changed => ctx.request_paint(),
            Outcome::Close => self.close(ctx),
            Outcome::Dismiss => {
                self.fold();
                self.swallowing = true;
                ctx.request_paint();
            }
            Outcome::Reopen => {
                self.close(ctx);
                return false;
            }
            Outcome::Choose(level, row) => {
                if let Some(item) = leaf(&laid, level, row) {
                    item.pressed(ctx);
                }
                self.fold();
                ctx.release_pointer();
                ctx.request_paint();
            }
            Outcome::Slide(level, row, value) => {
                slide(&laid, (level, row), value, ctx);
                self.adopt(level, row, value);
                ctx.request_paint();
            }
        }
        ctx.set_handled();
        true
    }

    pub fn paint(&mut self, ctx: &mut PaintCtx<'_>) {
        if self.items.is_empty() {
            return;
        }
        let dropped = self.placed(ctx.bounds().origin, ctx.viewport());
        let open = self.open;
        let items = &self.items;
        let cascade = &mut self.cascade;
        let mut closed = false;
        ctx.topmost(|ctx| {
            ctx.motion_scope(SCOPE, |ctx| {
                let shown = cascade.root_mut().reveal(ctx, open);
                if shown <= 0.0 {
                    closed = !open;
                    return;
                }
                let laid = lay(items, cascade, dropped, ctx.theme(), ctx.viewport());
                let (panel, rect) = laid[0];
                panel.paint(
                    ctx,
                    cascade.root_mut(),
                    rect,
                    shown,
                    dropped.pivot(),
                    |_, _| {},
                );
                cascade.paint_branches(ctx, &laid, shown);
            });
        });
        if closed {
            self.items.clear();
        }
    }

    fn show(
        &mut self,
        items: impl IntoIterator<Item = MenuItem>,
        origin: Origin,
        ctx: &mut EventCtx<'_>,
    ) -> bool {
        let items = tidy(items);
        if !items.iter().any(|item| item.kind == Kind::Item) {
            return false;
        }
        self.size = Panel::new(&items, ControlSize::default()).size_beside(ctx.theme());
        self.items = items;
        self.origin = origin;
        self.open = true;
        self.pick.cancel();
        self.swallowing = false;
        self.cascade = Cascade::default();
        *self.cascade.root_mut() = Listing::unseen();
        ctx.capture_pointer_exclusively();
        ctx.request_focus();
        ctx.request_paint();
        ctx.set_handled();
        true
    }

    fn fold(&mut self) {
        self.open = false;
        self.pick.cancel();
        self.cascade.collapse();
        self.cascade.root_mut().highlight(None);
    }

    fn adopt(&mut self, level: usize, row: usize, value: f32) {
        let mut items = &mut self.items;
        for opened_by in self.cascade.path(level) {
            items = &mut items[opened_by].children;
        }
        if let Some(slider) = items[row].slider.as_mut() {
            slider.value = value;
        }
    }

    fn swallowed(&mut self, event: &Event, ctx: &mut EventCtx<'_>) -> bool {
        if !self.swallowing {
            return false;
        }
        match event {
            Event::PointerReleased { .. } => {
                self.swallowing = false;
                ctx.release_pointer();
                ctx.set_handled();
                true
            }
            Event::FocusLost => {
                self.swallowing = false;
                ctx.release_pointer();
                false
            }
            _ => false,
        }
    }

    fn placed(&self, origin: Point, viewport: Size) -> DropdownPlacement {
        match self.origin {
            Origin::Point(at) => point_panel(
                Point::new(origin.x + at.x, origin.y + at.y),
                self.size,
                viewport,
            ),
            Origin::Under(under, align) => {
                let x = match align {
                    DropAlign::Start => origin.x + under.x(),
                    DropAlign::End => origin.x + under.max_x() - self.size.width,
                };
                let target = Rect::new(x, origin.y + under.y(), under.width(), under.height());
                drop_panel(target, DROP_GAP, self.size, viewport)
            }
        }
    }
}

fn lay<'a>(
    items: &'a [MenuItem],
    cascade: &mut Cascade,
    dropped: DropdownPlacement,
    theme: &Theme,
    viewport: Size,
) -> Laid<'a> {
    let panel = Panel::new(items, ControlSize::default());
    cascade.lay(panel, dropped.rect(), theme, viewport)
}

fn pointed(cascade: &mut Cascade, laid: &Laid<'_>, event: &Event) -> Outcome {
    match cascade.pointer(laid, event) {
        Some(Pointed::Slid { level, row, value }) => Outcome::Slide(level, row, value),
        Some(Pointed::Changed) => Outcome::Changed,
        _ => Outcome::Kept,
    }
}

fn tidy(items: impl IntoIterator<Item = MenuItem>) -> Vec<MenuItem> {
    let mut filtered: Vec<MenuItem> = Vec::new();
    for item in items {
        let after_separator = filtered
            .last()
            .is_none_or(|last| last.kind == Kind::Separator);
        if item.kind == Kind::Separator && after_separator {
            continue;
        }
        filtered.push(item);
    }
    while filtered
        .last()
        .is_some_and(|last| last.kind == Kind::Separator)
    {
        filtered.pop();
    }
    filtered
}
