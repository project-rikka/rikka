use rikka_figure::{Form, Frame, Look, Shape as Outline};
use rikka_image_edit::{Flip, Invert, QuarterTurn, Reposition, Resampling};
use rikka_psd::BlendMode;
use rikka_test_property::{Property, Source as Random, StateMachine};
use rikka_types::{Color, Point};

use crate::support::*;
use paint_document::{
    AddMethod, Area, Combine, Figure, FigureEdit, Flood, FloodMode, Layer, Modify, Placement,
    Region, Reshape, Saving, Shape, Source,
};

const WIDTH: u32 = 9;
const HEIGHT: u32 = 7;
const LARGEST: u32 = 16;
const STEPS: usize = 24;
const TOLERANCE: i32 = 2;

#[derive(Clone, Debug, PartialEq)]
struct Seen {
    size: (u32, u32),
    pixels: Vec<u8>,
    selection: Region,
    layers: Vec<Layer>,
}

impl Seen {
    fn of(document: &Document) -> Seen {
        Seen {
            size: (document.width(), document.height()),
            pixels: whole_pixels(document),
            selection: document.selection().clone(),
            layers: document.layers(),
        }
    }
}

struct Painting {
    document: Document,
    seen: Vec<Seen>,
}

#[derive(Clone, Debug)]
enum Step {
    Edit(Edit),
    Reopen,
}

fn colour(source: &mut Random) -> Color {
    let [red, green, blue, alpha] = source.pick(&[RED, BLUE, WHITE, [10, 200, 90, 128]]);
    Color::rgba8(red, green, blue, alpha)
}

fn coordinate(source: &mut Random) -> f32 {
    f32::from(source.int(-3..=12_i8)) * 0.5 + 1.0
}

impl Painting {
    fn over_a_picture() -> Painting {
        let pixels: Vec<[u8; 4]> = (0..WIDTH * HEIGHT)
            .map(|at| [(at * 4) as u8, 255 - (at * 3) as u8, 60, 255])
            .collect();
        Painting::over(opened_picture("any-edits.png", WIDTH, &pixels))
    }

    fn over(document: Document) -> Painting {
        let seen = vec![Seen::of(&document)];
        Painting { document, seen }
    }

    fn layer(&self, source: &mut Random) -> LayerId {
        fn gather(layers: &[Layer], ids: &mut Vec<LayerId>) {
            for layer in layers {
                ids.push(layer.id);
                gather(&layer.children, ids);
            }
        }
        let mut ids = Vec::new();
        gather(&self.document.layers(), &mut ids);
        source.pick(&ids)
    }

    fn selecting(&self, source: &mut Random) -> Edit {
        let combine = source.pick(&[
            Combine::Replace,
            Combine::Union,
            Combine::Exclude,
            Combine::Intersect,
            Combine::Xor,
        ]);
        let (left, top) = (coordinate(source), coordinate(source));
        let (width, height) = (coordinate(source), coordinate(source));
        let radius = source.int(0..=4_u32);
        match source.below(6) {
            0 => Edit::SelectShape {
                shape: Shape::rectangle(left, top, width, height),
                combine,
            },
            1 => Edit::SelectShape {
                shape: Shape::ellipse(left, top, width, height),
                combine,
            },
            2 => Edit::MagicWand {
                flood: self.flood(source),
                combine,
            },
            3 => Edit::SelectLayer {
                layer: self.layer(source),
                combine,
            },
            4 => Edit::ModifySelection(source.pick(&[
                Modify::Expand(radius),
                Modify::Contract(radius),
                Modify::Feather(radius as f32),
                Modify::Border(radius),
                Modify::Smooth(radius),
            ])),
            _ => Edit::MoveSelection {
                dx: source.int(-4..=4_i32),
                dy: source.int(-4..=4_i32),
            },
        }
    }

    fn flood(&self, source: &mut Random) -> Flood {
        let sampled = match source.bool() {
            true => Source::Image,
            false => Source::Layer(self.layer(source)),
        };
        Flood::from_point(coordinate(source), coordinate(source))
            .tolerance(source.float(0.0..=1.0_f32))
            .mode(source.pick(&[FloodMode::Contiguous, FloodMode::Global]))
            .source(sampled)
            .anti_aliased(source.bool())
    }

    fn painting(&self, source: &mut Random) -> Edit {
        let layer = self.layer(source);
        match source.below(6) {
            0 => Edit::Fill {
                layer,
                color: colour(source),
            },
            1 => Edit::Erase {
                layer,
                background: colour(source),
            },
            2 => Edit::Bucket {
                layer,
                flood: self.flood(source),
                color: colour(source),
            },
            3 => Edit::Develop {
                layer,
                recipe: Recipe::new().then(Invert),
            },
            4 => Edit::Develop {
                layer,
                recipe: Recipe::new().then(Reposition::new([
                    [1.0, 0.0, f64::from(coordinate(source))],
                    [0.0, 1.0, f64::from(coordinate(source))],
                    [0.0, 0.0, 1.0],
                ])),
            },
            _ => {
                let from = Point::new(coordinate(source), coordinate(source));
                let to = Point::new(from.x + 3.0, from.y + 2.0);
                let form = Form::Shape {
                    shape: Outline::Rectangle { radius: 0.0 },
                    frame: Frame::from_corners(from, to),
                    look: Look {
                        fill: Some(colour(source)),
                        outline: None,
                    },
                };
                Edit::Figures {
                    layer,
                    change: FigureEdit::Add {
                        figures: vec![Figure::new(self.document.figure_ids().next(), form)],
                        by: AddMethod::Draw,
                    },
                }
            }
        }
    }

    fn arranging(&self, source: &mut Random) -> Edit {
        let layer = self.layer(source);
        let other = self.layer(source);
        match source.below(12) {
            0..=1 => Edit::NewLayer {
                above: layer,
                name: "new".to_owned(),
            },
            2 => Edit::DuplicateLayer {
                layer,
                name: "copy".to_owned(),
            },
            3 => Edit::DeleteLayer { layer },
            4 => Edit::MoveLayer {
                layer,
                to: source.pick(&[
                    Placement::Above(other),
                    Placement::Below(other),
                    Placement::Into(other),
                    Placement::Forward,
                    Placement::Backward,
                ]),
            },
            5 => Edit::SetOpacity {
                layer,
                opacity: source.float(0.0..=1.0_f32),
            },
            6 => Edit::SetBlend {
                layer,
                blend: source.pick(&[BlendMode::Multiply, BlendMode::Screen, BlendMode::Normal]),
            },
            7 => Edit::MergeDown { layer },
            8 => Edit::MergeVisible,
            9 => Edit::Flatten,
            10 => Edit::LayerFromBackground {
                name: "paper".to_owned(),
            },
            _ => Edit::Show {
                layer,
                visible: source.bool(),
            },
        }
    }

    fn reshaping(&self, source: &mut Random) -> Edit {
        let area = Area::new(
            source.int(0..=6_u32),
            source.int(0..=5_u32),
            source.int(1..=8_u32),
            source.int(1..=8_u32),
        );
        match source.below(4) {
            0 => Edit::Crop(Region::rectangle(area)),
            1 => Edit::Reshape(Reshape::Resize {
                width: source.int(1..=LARGEST),
                height: source.int(1..=LARGEST),
                resampling: Resampling::default(),
            }),
            _ => Edit::Reshape(source.pick(&[
                Reshape::Flip(Flip::Horizontal),
                Reshape::Flip(Flip::Vertical),
                Reshape::Turn(QuarterTurn::Clockwise),
                Reshape::Turn(QuarterTurn::CounterClockwise),
            ])),
        }
    }

    fn travel(&mut self, edit: &Edit, to: usize) {
        self.document.apply(edit).expect("a journey in history");
        assert_eq!(self.document.history().current(), to);
        assert_seen(
            &Seen::of(&self.document),
            &self.seen[to],
            &format!("{edit:?}"),
        );
    }

    fn reopen(&mut self) {
        let path = std::env::temp_dir().join("rikka-paint-document-any-edits.psd");
        self.document
            .save(&path, &Saving::default())
            .expect("a save");
        let reopened = Document::open(&path, &imaging()).expect("what was saved opens");
        assert_eq!(reopened.width(), self.document.width());
        assert_eq!(reopened.height(), self.document.height());
        let (mine, theirs) = (whole_pixels(&self.document), whole_pixels(&reopened));
        assert_close(&mine, &theirs, "a reopened file");
    }
}

fn assert_seen(now: &Seen, then: &Seen, after: &str) {
    assert_eq!(now.size, then.size, "{after}");
    assert_eq!(now.selection, then.selection, "{after}");
    assert_eq!(now.layers, then.layers, "{after}");
    assert_close(&now.pixels, &then.pixels, after);
}

fn assert_close(mine: &[u8], theirs: &[u8], after: &str) {
    assert_eq!(mine.len(), theirs.len(), "{after}");
    let pairs = mine
        .as_chunks::<4>()
        .0
        .iter()
        .zip(theirs.as_chunks::<4>().0);
    let seen = |[red, green, blue, alpha]: [u8; 4]| {
        [red, green, blue, 255].map(|value| i32::from(value) * i32::from(alpha) / 255)
    };
    for (at, (mine, theirs)) in pairs.enumerate() {
        let close = seen(*mine)
            .iter()
            .zip(seen(*theirs))
            .all(|(one, other)| (one - other).abs() <= TOLERANCE);
        assert!(close, "pixel {at}: {mine:?} or {theirs:?}, {after}");
    }
}

impl StateMachine for Painting {
    type Operation = Step;

    fn operation(&self, source: &mut Random) -> Step {
        Step::Edit(match source.below(20) {
            0..=4 => self.selecting(source),
            5..=8 => self.painting(source),
            9..=12 => self.arranging(source),
            13..=14 => self.reshaping(source),
            15..=16 => Edit::Undo,
            17 => Edit::Redo,
            18 => Edit::Revisit(source.below(self.seen.len())),
            _ => return Step::Reopen,
        })
    }

    fn apply(&mut self, step: &Step) {
        let Step::Edit(edit) = step else {
            return self.reopen();
        };
        let history = self.document.history();
        let (at, last) = (history.current(), history.actions().len() - 1);
        match edit {
            Edit::Undo => return self.travel(edit, at.saturating_sub(1)),
            Edit::Redo => return self.travel(edit, (at + 1).min(last)),
            Edit::Revisit(to) => return self.travel(edit, (*to).min(last)),
            _ => {}
        }
        let before = self.document.history().actions().to_vec();
        let applied = self.document.apply(edit);
        let now = Seen::of(&self.document);
        let current = self.document.history().current();
        if applied.is_err() || current == at {
            assert_seen(&now, &self.seen[at], &format!("{edit:?} changed nothing"));
            assert_eq!(before, self.document.history().actions());
            return;
        }
        assert_eq!(current, at + 1);
        self.seen.truncate(current);
        self.seen.push(now);
    }
}

fn check(start: impl Fn() -> Painting) {
    Property::new()
        .cases(32)
        .steps(1..=STEPS)
        .check_machine(start);
}

#[test]
fn any_edits_of_a_picture_undo_redo_and_save_exactly() {
    check(Painting::over_a_picture);
}

#[test]
fn any_edits_of_a_layered_file_undo_redo_and_save_exactly() {
    check(|| Painting::over(opened_psd("any-edits-layered.psd")));
}
