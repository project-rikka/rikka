use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::{Color, Point, Rect, Size};
use rikka_ui::*;
use rikka_widgets::*;

use crate::common::{UNCOVERED, pixel, renderer};

const VIEW: u32 = 300;
const ROWS: usize = 12;
const ROW: f32 = 7.0;

const DOTS: usize = 9;
const DOT: f32 = 5.0;
const PITCH: f32 = 11.0;

const GROUND: (u8, u8, u8, u8) = (255, 0, 0, 255);
const FILL: (u8, u8, u8, u8) = (0, 0, 255, 255);
const LINE: (u8, u8, u8, u8) = (0, 255, 0, 255);

struct Ruled {
    scrolled: f32,
}

impl Widget for Ruled {
    type State = f32;

    fn layout(&self) -> Layout {
        Layout::row().size(Length::FILL, Length::FILL)
    }

    fn paint(&self, shift: &mut f32, ctx: &mut PaintCtx<'_>) {
        *shift = ctx.snap(self.scrolled);
    }

    fn children_offset(&self, shift: &f32, _bounds: Rect, _content: Size) -> Point {
        Point::new(0.0, -shift)
    }

    fn build(&self, _shift: &mut f32) -> Vec<Element> {
        let rows: Vec<Element> = (0..ROWS).map(|_| Element::new(Row).keyed("row")).collect();
        vec![column_of(rows).build()]
    }
}

struct Row;

impl Widget for Row {
    type State = ();

    fn layout(&self) -> Layout {
        Layout::row().size(Length::px(61.0), Length::px(ROW))
    }

    fn paint(&self, _state: &mut (), ctx: &mut PaintCtx<'_>) {
        let bounds = ctx.bounds();
        ctx.draw_quad(Quad::new(bounds).fill(Color::rgb(0.0, 0.0, 1.0)));
        let line = Rect::new(bounds.x(), bounds.y(), bounds.width(), 1.0);
        ctx.draw_quad(Quad::new(line).fill(Color::rgb(0.0, 1.0, 0.0)));
    }
}

fn drawn(scale: f32, scrolled: f32) -> Vec<u8> {
    rendered(scale, move || Element::new(Ruled { scrolled }))
}

fn rendered(scale: f32, view: impl Fn() -> Element + Send + Sync + 'static) -> Vec<u8> {
    let mut renderer = renderer();
    let mut target = renderer.create_target(VIEW, VIEW).unwrap();
    let mut scene = Scene::new();
    let mut ui = Ui::new((), move |_: &()| view(), Theme::dark());
    ui.set_background(Some(UNCOVERED));
    let logical = VIEW as f32 / scale;
    ui.set_viewport(Size::new(logical, logical), scale);
    for _ in 0..2 {
        ui.render(&mut scene);
    }
    renderer.draw(&mut scene, &mut target).unwrap();
    renderer.read_pixels(&mut target).unwrap()
}

fn dots() -> Element {
    let dots: Vec<Element> = (0..DOTS)
        .map(|_| {
            container(spacer())
                .background(Color::rgb(0.0, 0.0, 1.0))
                .radius(DOT / 2.0)
                .clip_content()
                .width(Length::px(DOT))
                .height(Length::px(DOT))
                .build()
        })
        .collect();
    row_of(dots).gap(PITCH - DOT).build()
}

#[test]
fn equal_dots_look_equal_wherever_they_stand() {
    for scale in [1.25f32, 1.5, 1.75] {
        let pixels = rendered(scale, dots);
        let side = (DOT * scale + 0.5).floor() as usize;
        let dot = |index: usize| -> Vec<_> {
            let left = (index as f32 * PITCH * scale + 0.5).floor() as usize;
            (0..side * side)
                .map(|at| {
                    let (x, y) = (left + at % side, at / side);
                    pixel(&pixels, VIEW as usize, x, y)
                })
                .collect()
        };
        let first = dot(0);
        assert_ne!(first[side * side / 2], GROUND);
        for index in 1..DOTS {
            assert_eq!(dot(index), first, "dot {index} at {scale}");
        }
    }
}

fn beside_a_unit(side: f32, clips: bool) -> Element {
    let fill = container(spacer())
        .background(Color::rgb(0.0, 0.0, 1.0))
        .width(Length::px(side))
        .height(Length::px(side));
    let frame = container(fill)
        .width(Length::px(side))
        .height(Length::px(side));
    let frame = match clips {
        true => frame.clip_content(),
        false => frame,
    };
    let unit = container(spacer())
        .width(Length::px(1.0))
        .height(Length::px(1.0));
    row_of(vec![unit.build(), frame.build()]).build()
}

#[test]
fn square_clip_cuts_nothing_off_what_fills_it() {
    for scale in [1.25f32, 1.5, 1.75] {
        for side in [41.0, 42.0, 43.0, 44.0] {
            let clipped = rendered(scale, move || beside_a_unit(side, true));
            let whole = rendered(scale, move || beside_a_unit(side, false));
            assert!(clipped == whole, "{side} at {scale}");
        }
    }
}

#[test]
fn whole_logical_edges_stay_sharp_and_hairlines_stay_even() {
    for scale in [1.25, 1.5, 1.75, 2.5] {
        for scrolled in [0.0, 1.3, 5.7] {
            let pixels = drawn(scale, scrolled);
            let at = |x: usize, y: usize| pixel(&pixels, VIEW as usize, x, y);
            for y in 0..VIEW as usize {
                for x in 0..VIEW as usize {
                    assert!(
                        [GROUND, FILL, LINE].contains(&at(x, y)),
                        "({x}, {y}) is blurred to {:?} at {scale} scrolled by {scrolled}",
                        at(x, y)
                    );
                }
            }
            let column: Vec<_> = (0..VIEW as usize).map(|y| at(2, y)).collect();
            let runs: Vec<usize> = column
                .chunk_by(|a, b| a == b)
                .filter(|run| run[0] == LINE)
                .map(<[_]>::len)
                .skip(1)
                .collect();
            assert_eq!(runs, vec![scale.floor() as usize; runs.len()]);
            assert!(runs.len() >= ROWS - 2);
        }
    }
}
