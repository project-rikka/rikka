use glam::Vec2;

const HALVINGS: usize = 18;
const TURNS: usize = 45;
const NARROWINGS: u32 = 8;

/// Where charts go in the unit square.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Packing {
    /// The least gap between charts and to the border, as a share of the square.
    pub margin: f32,
    /// Lets charts turn to take less room.
    pub turns: bool,
}

struct Piece {
    chart: usize,
    size: Vec2,
}

/// A stretch of the border that everything placed so far leaves upwards.
struct Ledge {
    left: f32,
    width: f32,
    height: f32,
}

/// Places charts side by side at one common scale, which it answers. The margin gets narrower when
/// so many charts would leave no room for themselves.
pub fn pack(charts: &mut [Vec<Vec2>], packing: Packing) -> f32 {
    let mut pieces: Vec<Piece> = charts
        .iter_mut()
        .enumerate()
        .filter(|(_, points)| !points.is_empty())
        .map(|(chart, points)| Piece {
            chart,
            size: straighten(points, packing.turns),
        })
        .collect();
    pieces.sort_by(|a, b| {
        b.size
            .y
            .total_cmp(&a.size.y)
            .then(b.size.x.total_cmp(&a.size.x))
            .then(a.chart.cmp(&b.chart))
    });
    let area: f32 = pieces.iter().map(|piece| piece.size.x * piece.size.y).sum();
    if area <= 0.0 {
        return 1.0;
    }
    let longest = pieces
        .iter()
        .map(|piece| piece.size.max_element())
        .fold(0.0f32, f32::max);
    let most = (1.0 / area.sqrt()).min(1.0 / longest) * 1.01;
    let margins = (0..NARROWINGS).map(|step| packing.margin / (1u32 << step) as f32);
    let Some((scale, places)) = margins
        .chain([0.0])
        .find_map(|margin| largest(&pieces, most, margin))
    else {
        return 1.0;
    };
    for (piece, place) in pieces.iter().zip(&places) {
        for point in &mut charts[piece.chart] {
            *point = *point * scale + *place;
        }
    }
    scale
}

/// The largest scale up to `most` at which all pieces fit, and where they go.
fn largest(pieces: &[Piece], most: f32, margin: f32) -> Option<(f32, Vec<Vec2>)> {
    let (mut low, mut high) = (0.0, most);
    let mut best = None;
    for _ in 0..HALVINGS {
        let scale = (low + high) * 0.5;
        match arrange(pieces, scale, margin) {
            Some(places) => {
                best = Some((scale, places));
                low = scale;
            }
            None => high = scale,
        }
    }
    best
}

fn straighten(points: &mut [Vec2], turns: bool) -> Vec2 {
    let bounds = |angle: f32| {
        let turn = Vec2::from_angle(angle);
        let (mut low, mut high) = (Vec2::INFINITY, Vec2::NEG_INFINITY);
        for point in points.iter() {
            let turned = turn.rotate(*point);
            low = low.min(turned);
            high = high.max(turned);
        }
        (low, high)
    };
    let mut angle = 0.0;
    if turns {
        let quarter = std::f32::consts::FRAC_PI_2;
        let area = |angle: f32| {
            let (low, high) = bounds(angle);
            (high - low).element_product()
        };
        let mut least = area(0.0) * 0.98;
        for step in 1..TURNS {
            let candidate = quarter * step as f32 / TURNS as f32;
            let size = area(candidate);
            if size < least {
                (least, angle) = (size, candidate);
            }
        }
    }
    let (low, high) = bounds(angle);
    let size = high - low;
    let lies = turns && size.x > size.y;
    let turn = Vec2::from_angle(angle);
    for point in points.iter_mut() {
        let moved = turn.rotate(*point) - low;
        *point = match lies {
            true => Vec2::new(size.y - moved.y, moved.x),
            false => moved,
        };
    }
    match lies {
        true => Vec2::new(size.y, size.x),
        false => size,
    }
}

fn arrange(pieces: &[Piece], scale: f32, margin: f32) -> Option<Vec<Vec2>> {
    let mut skyline = vec![Ledge {
        left: margin * 0.5,
        width: 1.0 - margin,
        height: margin * 0.5,
    }];
    let mut places = Vec::with_capacity(pieces.len());
    for piece in pieces {
        let size = piece.size * scale + Vec2::splat(margin);
        let mut best: Option<(f32, f32)> = None;
        for start in 0..skyline.len() {
            let left = skyline[start].left;
            if left + size.x > 1.0 - margin * 0.5 + 1e-6 {
                break;
            }
            let floor = skyline[start..]
                .iter()
                .take_while(|ledge| ledge.left < left + size.x)
                .map(|ledge| ledge.height)
                .fold(0.0, f32::max);
            if floor + size.y <= 1.0 - margin * 0.5 + 1e-6
                && best.is_none_or(|(_, lowest)| floor < lowest)
            {
                best = Some((left, floor));
            }
        }
        let (left, floor) = best?;
        places.push(Vec2::new(left, floor) + Vec2::splat(margin * 0.5));
        raise(&mut skyline, left, size.x, floor + size.y);
    }
    Some(places)
}

fn raise(skyline: &mut Vec<Ledge>, left: f32, width: f32, height: f32) {
    let right = left + width;
    let mut next = Vec::with_capacity(skyline.len() + 2);
    for ledge in skyline.drain(..) {
        let end = ledge.left + ledge.width;
        if end <= left || ledge.left >= right {
            next.push(ledge);
            continue;
        }
        if ledge.left < left {
            next.push(Ledge {
                width: left - ledge.left,
                ..ledge
            });
        }
        if end > right {
            next.push(Ledge {
                left: right,
                width: end - right,
                ..ledge
            });
        }
    }
    next.push(Ledge {
        left,
        width,
        height,
    });
    next.sort_by(|a, b| a.left.total_cmp(&b.left));
    *skyline = next;
}
