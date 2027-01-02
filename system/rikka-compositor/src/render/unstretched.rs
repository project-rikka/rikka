use rikka_compositor_geometry::{Buffer, Logical, Physical, Rect, Scale, Size};
use rikka_compositor_surface::Surface;

#[derive(Debug, Clone, Copy)]
struct Side {
    start: f64,
    length: f64,
    buffer: f64,
    logical: f64,
    shown: f64,
    scale: f64,
}

impl Side {
    fn fits_unstretched(self) -> bool {
        let drawn_for_scale = (self.length / self.scale - self.logical).abs() < 1.0;
        let whole = self.start.fract() == 0.0 && self.length.fract() == 0.0;
        let reachable = self.shown <= self.length || self.start + self.length >= self.buffer;
        drawn_for_scale && whole && reachable
    }
}

pub(super) fn unstretched_source(
    surface: &Surface,
    shown: Size<i32, Physical>,
    scale: Scale<f64>,
) -> Option<Rect<f64, Buffer>> {
    let source = surface.source_in_buffer()?;
    if !surface.sized_in_pixels() {
        return Some(source);
    }
    let transform = surface.transform();
    let buffer = surface.buffer_size()?.to_f64();
    let logical: Size<f64, Logical> = surface.size()?.to_f64().transformed(transform);
    let shown = shown.to_f64().transformed(transform);
    let scale = match transform.swaps_axes() {
        true => Scale {
            x: scale.y,
            y: scale.x,
        },
        false => scale,
    };
    let width = Side {
        start: source.loc.x,
        length: source.size.w,
        buffer: buffer.w,
        logical: logical.w,
        shown: shown.w,
        scale: scale.x,
    };
    let height = Side {
        start: source.loc.y,
        length: source.size.h,
        buffer: buffer.h,
        logical: logical.h,
        shown: shown.h,
        scale: scale.y,
    };
    Some(
        match width.fits_unstretched() && height.fits_unstretched() {
            true => Rect::new(source.loc, Size::new(shown.w, shown.h)),
            false => source,
        },
    )
}
