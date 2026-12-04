use paint_document::{Area, Combine, Region, Shape, Span};
use rikka_test_property::{Source, StateMachine, check_machine};

const CANVAS: Area = Area::sized(40, 40);
const SIDE: u32 = 24;
const FIELD: u32 = SIDE + 8;
const KINDS: [Combine; 5] = [
    Combine::Replace,
    Combine::Union,
    Combine::Exclude,
    Combine::Intersect,
    Combine::Xor,
];

type Bitmap = Vec<bool>;

fn area(source: &mut Source) -> Area {
    let (left, top) = (source.int(0..=SIDE), source.int(0..=SIDE));
    Area::new(
        left,
        top,
        source.int(0..=FIELD - left),
        source.int(0..=FIELD - top),
    )
}

fn corner(source: &mut Source) -> (f32, f32) {
    (
        source.float(-2.0..=SIDE as f32 + 2.0),
        source.float(-2.0..=SIDE as f32 + 2.0),
    )
}

#[derive(Clone, Debug)]
enum Operand {
    Rectangle(Area),
    Ellipse((f32, f32), (f32, f32)),
    Lasso(Vec<(f32, f32)>),
}

impl Operand {
    fn region(&self) -> Region {
        let canvas = Area::sized(SIDE, SIDE);
        match self {
            Operand::Rectangle(area) => Region::rectangle(*area),
            Operand::Ellipse((x, y), (width, height)) => Shape::ellipse(*x, *y, *width, *height)
                .region(canvas)
                .footprint(),
            Operand::Lasso(trail) => Shape::lasso(trail.iter().copied())
                .region(canvas)
                .footprint(),
        }
    }
}

#[derive(Clone, Debug)]
enum Operation {
    Combine(Combine, Operand),
    Clip(Area),
    Invert,
}

fn bitmap(region: &Region) -> Bitmap {
    (0..FIELD * FIELD)
        .map(|at| region.coverage(at % FIELD, at / FIELD) > 0)
        .collect()
}

fn assert_canonical(region: &Region) {
    for (y, row) in region.rows() {
        for span in row {
            assert!(
                span.start < span.end && span.coverage == Span::FULL,
                "{y}: {row:?}"
            );
        }
        for pair in row.windows(2) {
            assert!(
                pair[0].end < pair[1].start,
                "row {y} is not canonical: {row:?}"
            );
        }
    }
    let marked: Vec<(u32, u32)> = (0..FIELD * FIELD)
        .filter(|&at| region.coverage(at % FIELD, at / FIELD) > 0)
        .map(|at| (at % FIELD, at / FIELD))
        .collect();
    let tight = marked
        .iter()
        .fold(None, |bounds: Option<(u32, u32, u32, u32)>, &(x, y)| {
            Some(match bounds {
                None => (x, y, x + 1, y + 1),
                Some((left, top, right, bottom)) => {
                    (left.min(x), top.min(y), right.max(x + 1), bottom.max(y + 1))
                }
            })
        });
    assert_eq!(
        region.bounds(),
        tight.map(|(left, top, right, bottom)| Area::new(left, top, right - left, bottom - top))
    );
}

struct Selection {
    region: Region,
    model: Bitmap,
}

impl StateMachine for Selection {
    type Operation = Operation;

    fn operation(&self, source: &mut Source) -> Operation {
        match source.below(6) {
            0 => Operation::Clip(area(source)),
            1 => Operation::Invert,
            _ => {
                let operand = match source.below(4) {
                    0 => Operand::Ellipse(corner(source), corner(source)),
                    1 => Operand::Lasso(source.vec(0..=6, corner)),
                    _ => Operand::Rectangle(area(source)),
                };
                Operation::Combine(source.pick(&KINDS), operand)
            }
        }
    }

    fn apply(&mut self, operation: &Operation) {
        let canvas = Area::sized(SIDE, SIDE);
        let inside = |area: Area, at: u32| {
            let (x, y) = (at % FIELD, at / FIELD);
            x >= area.left && x < area.right() && y >= area.top && y < area.top + area.height
        };
        match operation {
            Operation::Combine(kind, operand) => {
                let added = operand.region();
                let theirs = bitmap(&added);
                let combined = self.region.combine(*kind, added.clone());
                for (mine, other) in self.model.iter_mut().zip(&theirs) {
                    *mine = match kind {
                        Combine::Replace => *other,
                        Combine::Union => *mine || *other,
                        Combine::Exclude => *mine && !*other,
                        Combine::Intersect => *mine && *other,
                        Combine::Xor => *mine != *other,
                    };
                }
                if matches!(kind, Combine::Union | Combine::Intersect | Combine::Xor) {
                    assert_eq!(added.combine(*kind, self.region.clone()), combined);
                }
                if matches!(kind, Combine::Union | Combine::Intersect) {
                    assert_eq!(combined.combine(*kind, added), combined);
                }
                self.region = combined;
            }
            Operation::Clip(area) => {
                self.region = self.region.clipped(*area);
                for (at, mine) in self.model.iter_mut().enumerate() {
                    *mine &= inside(*area, at as u32);
                }
            }
            Operation::Invert => {
                let inverted = self.region.inverted(canvas);
                assert_eq!(
                    bitmap(&inverted.inverted(canvas)),
                    bitmap(&self.region.clipped(canvas))
                );
                self.region = inverted;
                for (at, mine) in self.model.iter_mut().enumerate() {
                    *mine = !*mine && inside(canvas, at as u32);
                }
            }
        }
        assert_eq!(bitmap(&self.region), self.model);
        assert_canonical(&self.region);
        let probe = Area::new(2, 3, 5, 4);
        let full = (0..FIELD * FIELD).all(|at| !inside(probe, at) || self.model[at as usize]);
        assert_eq!(self.region.encloses(probe), full);
    }
}

#[test]
fn combining_selections_agrees_with_a_bitmap_and_stays_canonical() {
    check_machine(|| Selection {
        region: Region::default(),
        model: vec![false; (FIELD * FIELD) as usize],
    });
}

#[test]
fn shapes_clip_to_canvas_and_ignore_nan() {
    let region = Shape::rectangle(-5.0, -5.0, 100.0, 10.0).region(Area::sized(8, 8));
    let broken = Shape::lasso([(f32::NAN, 1.0), (1.0, 1.0), (5.0, 1.0), (5.0, 5.0)]);

    assert_eq!(region.rectangular(), Some(Area::new(0, 0, 8, 5)));
    assert!(!broken.region(CANVAS).is_empty());
    assert!(
        Shape::ellipse(f32::INFINITY, 0.0, 4.0, 4.0)
            .region(CANVAS)
            .is_empty()
    );
}
