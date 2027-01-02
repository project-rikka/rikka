use crate::geometry::Rect;

const STEPS: f64 = 256.0;
const LEAST: f64 = 1.0 / STEPS;

/// Where a picture shows and, unless it is all of it, its part that shows
/// there, by its corner and size in whole 256ths of a pixel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub area: Rect,
    pub source: Option<[f64; 4]>,
}

impl View {
    /// What of a picture shows in `clip` when its `part`, by its edges, fills
    /// `area`. The part may reach beyond the left and upper edge of the
    /// picture, where nothing shows. A part that reaches beyond the others is
    /// of a picture of another size, and all of this one takes its place.
    #[must_use]
    pub fn of(
        area: Rect,
        clip: Option<Rect>,
        size: [u32; 2],
        part: Option<[f64; 4]>,
    ) -> Option<Self> {
        let clipped = clip.map_or(area, |clip| area.intersection(&clip));
        if clipped.is_empty() {
            return None;
        }
        let [width, height] = size.map(f64::from);
        let whole = Self {
            area: clipped,
            source: None,
        };
        let part = match part {
            None if clipped == area => return Some(whole),
            None => [0.0, 0.0, width, height],
            Some([_, _, right, bottom]) if right > width || bottom > height => return Some(whole),
            Some(part) => part,
        };
        let [left, top, right, bottom] = part;
        let ([start, end], [x, width]) = along(
            [left, right],
            [area.left, area.right],
            [clipped.left, clipped.right],
            width,
        )?;
        let ([above, below], [y, height]) = along(
            [top, bottom],
            [area.top, area.bottom],
            [clipped.top, clipped.bottom],
            height,
        )?;
        Some(Self {
            area: Rect::new(start, above, end, below),
            source: Some([x, y, width, height]),
        })
    }
}

fn along(
    [from, to]: [f64; 2],
    [start, end]: [i32; 2],
    [first, last]: [i32; 2],
    len: f64,
) -> Option<([i32; 2], [f64; 2])> {
    let share = (to - from) / (f64::from(end) - f64::from(start));
    if !share.is_finite() || share <= 0.0 || len <= 0.0 {
        return None;
    }
    let missing = (-from / share).max(0.0).ceil() as i32;
    let first = first.max(start.saturating_add(missing));
    if first >= last {
        return None;
    }
    let within = |edge: i32| from + (f64::from(edge) - f64::from(start)) * share;
    let down_to_step = |place: f64| (place * STEPS).floor() / STEPS;
    let up_to_step = |place: f64| (place * STEPS).ceil() / STEPS;
    let near = down_to_step(within(first)).clamp(0.0, len - LEAST);
    let far = up_to_step(within(last)).clamp(near + LEAST, len);
    Some(([first, last], [near, far - near]))
}
