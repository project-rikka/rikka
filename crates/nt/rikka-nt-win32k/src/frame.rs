use crate::geometry::{Point, Rect};
use crate::metrics::Dots;
use crate::windows::{
    EXTENDED_CLIENT_EDGE, EXTENDED_DIALOG_FRAME, EXTENDED_LEFT_SCROLL_BAR, EXTENDED_STATIC_EDGE,
    EXTENDED_TOOL_WINDOW, STYLE_BORDER, STYLE_CAPTION, STYLE_CHILD, STYLE_DIALOG_FRAME,
    STYLE_HORIZONTAL_SCROLL, STYLE_MAXIMIZE_BOX, STYLE_MAXIMIZED, STYLE_MINIMIZE_BOX,
    STYLE_SYSTEM_MENU, STYLE_THICK_FRAME, STYLE_VERTICAL_SCROLL, Window,
};

const CAPTION_HEIGHT: i32 = 22;
const CAPTION_BUTTON_WIDTH: i32 = 36;
const LINE: i32 = 1;
const SCROLL_BAR_SIZE: i32 = 17;
const SIZING_PADDING: i32 = 4;
const CLIENT_EDGE: i32 = 2;

pub(crate) fn caption_height(dots: Dots) -> i32 {
    dots.scale(CAPTION_HEIGHT) + LINE
}

fn has(value: u32, bits: u32) -> bool {
    value & bits == bits
}

pub(crate) fn border(style: u32, extended: u32, dots: Dots) -> i32 {
    let edge = extended & (EXTENDED_STATIC_EDGE | EXTENDED_DIALOG_FRAME);
    let mut width = if edge == EXTENDED_STATIC_EDGE {
        1
    } else if extended & EXTENDED_DIALOG_FRAME != 0
        || style & (STYLE_THICK_FRAME | STYLE_DIALOG_FRAME) != 0
    {
        2
    } else {
        0
    };
    if has(style, STYLE_THICK_FRAME) || has(style, STYLE_CAPTION) {
        width += 1 + dots.scale(SIZING_PADDING);
    }
    if style & (STYLE_BORDER | STYLE_DIALOG_FRAME) != 0 || extended & EXTENDED_DIALOG_FRAME != 0 {
        width += 1;
    }
    width
}

fn border_of(window: &Window) -> i32 {
    border(window.style, window.extended_style, window.dots)
}

pub(crate) fn bar_width(window: &Window, rect: Rect) -> i32 {
    rect.width() - 2 * border_of(window)
}

pub(crate) fn bar_corner(window: &Window) -> Point {
    let border = border_of(window);
    let caption = if has(window.style, STYLE_CAPTION) {
        caption_height(window.dots)
    } else {
        0
    };
    Point {
        x: border,
        y: border + caption,
    }
}

pub(crate) fn scroll_bars(window: &Window, rect: Rect) -> [bool; 2] {
    bars_within(window, content(window, rect, 0))
}

fn bars_within(window: &Window, content: Rect) -> [bool; 2] {
    let size = window.dots.scale(SCROLL_BAR_SIZE);
    [
        has(window.style, STYLE_VERTICAL_SCROLL) && content.width() >= size,
        has(window.style, STYLE_HORIZONTAL_SCROLL) && content.height() > size,
    ]
}

fn content(window: &Window, rect: Rect, bar_height: i32) -> Rect {
    let border = border_of(window);
    let mut client = rect.inset(Rect::new(border, border, border, border));
    if has(window.style, STYLE_CAPTION) {
        client.top += caption_height(window.dots);
    }
    if bar_height > 0 {
        client.top += bar_height + LINE;
    }
    if has(window.extended_style, EXTENDED_CLIENT_EDGE) {
        client = client.inset(Rect::new(
            CLIENT_EDGE,
            CLIENT_EDGE,
            CLIENT_EDGE,
            CLIENT_EDGE,
        ));
    }
    client
}

pub(crate) fn default_client(window: &Window, rect: Rect, bar_height: i32) -> Rect {
    let mut client = content(window, rect, bar_height);
    let [is_vertical, is_horizontal] = bars_within(window, client);
    let bar_size = window.dots.scale(SCROLL_BAR_SIZE);
    if is_vertical {
        if has(window.extended_style, EXTENDED_LEFT_SCROLL_BAR) {
            client.left += bar_size;
        } else {
            client.right -= bar_size;
        }
    }
    if is_horizontal {
        client.bottom -= bar_size;
    }
    client.right = client.right.max(client.left);
    client.bottom = client.bottom.max(client.top);
    client
}

pub(crate) fn is_framed(window: &Window) -> bool {
    let frame = border_of(window) + caption_height(window.dots);
    has(window.style, STYLE_CAPTION)
        && window.style & STYLE_CHILD == 0
        && window.client.top - window.rect.top >= frame
}

pub(crate) fn sizing_buttons(window: &Window) -> u32 {
    if has(window.style, STYLE_SYSTEM_MENU) && window.extended_style & EXTENDED_TOOL_WINDOW == 0 {
        window.style & (STYLE_MINIMIZE_BOX | STYLE_MAXIMIZE_BOX)
    } else {
        0
    }
}

pub(crate) fn caption_buttons(window: &Window) -> Rect {
    if !has(window.style, STYLE_CAPTION | STYLE_SYSTEM_MENU) {
        return Rect::default();
    }
    let count = if sizing_buttons(window) == 0 { 1 } else { 3 };
    let border = border_of(window);
    let right = window.rect.width() - border;
    let mut top = (window.client.top - window.rect.top).clamp(0, border);
    if has(window.style, STYLE_MAXIMIZED) {
        top = top.max((-window.rect.top).clamp(0, border));
    }
    Rect::new(
        right - count * window.dots.scale(CAPTION_BUTTON_WIDTH),
        top,
        right,
        border + caption_height(window.dots),
    )
}

pub(crate) fn is_composed(window: &Window) -> bool {
    has(window.style, STYLE_THICK_FRAME)
        && window.style & STYLE_CHILD == 0
        && window.rect != window.client
        && !is_framed(window)
}

pub(crate) fn shown_part(window: &Window) -> Rect {
    let whole = Rect::from_size(0, 0, window.rect.width(), window.rect.height());
    let style = window.style;
    if style & STYLE_CHILD != 0 {
        return whole;
    }
    let border = border_of(window);
    if is_framed(window) {
        let top = border + caption_height(window.dots);
        return whole.inset(Rect::new(border, top, border, border));
    }
    if !has(style, STYLE_THICK_FRAME) && !has(style, STYLE_CAPTION) {
        return whole;
    }
    let (rect, client) = (window.rect, window.client);
    let gap = |gap: i32| gap.clamp(0, border);
    if has(style, STYLE_MAXIMIZED) {
        let (across, down) = (gap(-rect.left), gap(-rect.top));
        return whole.inset(Rect::new(across, down, across, down));
    }
    whole.inset(Rect::new(
        gap(client.left - rect.left),
        gap(client.top - rect.top),
        gap(rect.right - client.right),
        gap(rect.bottom - client.bottom),
    ))
}
