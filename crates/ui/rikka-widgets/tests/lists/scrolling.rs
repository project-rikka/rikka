use rikka_types::{Modifiers, PointerButton};
use std::time::{Duration, Instant};

use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::{Point, Size};
use rikka_ui::*;
use rikka_widgets::{column, *};

const VIEW: Size = Size::new(600.0, 300.0);

type Shape = fn() -> Element;

#[derive(State)]
struct Page {
    shape: Shape,
}

fn cards() -> Flex {
    let cards = (0..8).map(|i| {
        container(text(format!("card {i}")).title())
            .surface()
            .padding(Space::LOOSE)
    });
    column_of(cards).gap(Space::ROOMY).padding(Space::LOOSE)
}

fn header() -> Element {
    container(text("header")).padding(Space::ROOMY).build()
}

fn sidebar() -> Element {
    container(spacer()).width(Length::px(200.0)).build()
}

fn page_view(page: &Page) -> impl View {
    (page.shape)()
}

fn root() -> Element {
    scrollable(cards()).fill().build()
}

fn column_grow() -> Element {
    column! {
        header();
        scrollable(cards()).grow(1.0)
    }
    .fill()
    .build()
}

fn row_grow() -> Element {
    row! {
        sidebar();
        scrollable(cards()).grow(1.0)
    }
    .fill()
    .build()
}

fn column_row_grow() -> Element {
    column! {
        header();
        row! {
            sidebar();
            scrollable(cards()).grow(1.0)
        }
        .grow(1.0)
    }
    .fill()
    .build()
}

fn column_row_fill() -> Element {
    column! {
        header();
        row! {
            sidebar();
            scrollable(cards()).fill()
        }
        .grow(1.0)
    }
    .fill()
    .build()
}

fn scrolls(name: &str, shape: Shape) -> bool {
    let mut scene = Scene::new();
    let mut ui = TypedUi::new(Page { shape }, page_view, Theme::dark());
    ui.set_viewport(VIEW, 1.0);
    let settled = Instant::now() + Duration::from_secs(5);
    ui.render(Rendering::new(&mut scene).with_time(settled));
    ui.render(Rendering::new(&mut scene).with_time(settled));
    assert!(!ui.needs_render(), "{name}: never settled");

    ui.handle_event(Event::Scroll {
        source: ScrollSource::Wheel,
        position: Point::new(400.0, 150.0),
        delta: ScrollDelta::from_offset(Point::new(0.0, 60.0)),
        modifiers: Modifiers::NONE,
    });
    ui.needs_render()
}

#[test]
fn scrollable_scrolls_at_any_depth() {
    let shapes: [(&str, Shape); 5] = [
        ("root", root),
        ("column > grow", column_grow),
        ("row > grow", row_grow),
        ("column > row > grow", column_row_grow),
        ("column > row > fill", column_row_fill),
    ];
    let broken: Vec<&str> = shapes
        .into_iter()
        .filter(|(name, shape)| !scrolls(name, *shape))
        .map(|(name, _)| name)
        .collect();
    assert!(broken.is_empty(), "did not scroll: {broken:?}");
}

fn settle<S: State>(ui: &mut TypedUi<S>, from: Instant, scene: &mut Scene) -> Instant {
    let mut now = from;
    for _ in 0..16 {
        ui.render(Rendering::new(scene).with_time(now));
        if !ui.needs_render() {
            return now;
        }
        now += Duration::from_millis(120);
    }
    panic!("never settled");
}

type Watch = std::rc::Rc<std::cell::Cell<Rect>>;

struct Watched {
    at: Watch,
}

impl Widget for Watched {
    type State = ();

    fn layout(&self) -> Layout {
        Layout::column().width(Length::FILL)
    }

    fn behavior(&self, _state: &Self::State) -> Behavior {
        Behavior::TRACKS_PLACE
    }

    fn paint(&self, _state: &mut Self::State, ctx: &mut PaintCtx<'_>) {
        self.at.set(ctx.bounds());
    }
}

const LANE_ROW: f32 = 60.0;

#[derive(State)]
struct Laned {
    rows: usize,
    virtualized: bool,
    padding: f32,
    at: Watch,
    pressed: bool,
}

impl Laned {
    fn row(&self, index: usize) -> Element {
        let row = container(text(format!("row {index}")))
            .height(Length::px(LANE_ROW))
            .fill_width()
            .on_press(|laned: &mut Laned| laned.pressed = true)
            .focusless();
        match index {
            0 => Element::with_children(
                Watched {
                    at: self.at.clone(),
                },
                vec![row.build()],
            ),
            _ => row.build(),
        }
    }
}

fn laned(laned: &Laned) -> impl View {
    if laned.virtualized {
        let (rows, at) = (laned.rows, laned.at.clone());
        return lazy_column(rows, move |slot| {
            let index = slot.index;
            let row = container(text(format!("row {index}")))
                .height(Length::px(LANE_ROW))
                .fill_width();
            match index {
                0 => Element::with_children(Watched { at: at.clone() }, vec![row.build()]),
                _ => row.build(),
            }
        })
        .uniform(Length::px(LANE_ROW))
        .fill()
        .build();
    }
    let rows: Vec<Element> = (0..laned.rows).map(|index| laned.row(index)).collect();
    scrollable(
        column_of(rows)
            .padding(Inset::all(laned.padding))
            .fill_width(),
    )
    .fill()
    .build()
}

struct Lane {
    ui: TypedUi<Laned>,
    scene: Scene,
    now: Instant,
}

impl Lane {
    fn showing(rows: usize, virtualized: bool) -> Self {
        Self::padded(rows, virtualized, 0.0)
    }

    fn padded(rows: usize, virtualized: bool, padding: f32) -> Self {
        let mut scene = Scene::new();
        let mut ui = TypedUi::new(
            Laned {
                rows,
                virtualized,
                padding,
                at: Watch::default(),
                pressed: false,
            },
            laned,
            Theme::dark(),
        );
        ui.set_viewport(VIEW, 1.0);
        let now = settle(&mut ui, Instant::now(), &mut scene);
        Lane { ui, scene, now }
    }

    fn row(&self) -> Rect {
        self.ui.state().at.get()
    }

    fn press(&mut self, at: Point) -> bool {
        for event in [
            Event::PointerMoved(at),
            Event::PointerPressed {
                position: at,
                button: PointerButton::Primary,
                modifiers: Modifiers::NONE,
            },
            Event::PointerReleased {
                position: at,
                button: PointerButton::Primary,
                modifiers: Modifiers::NONE,
            },
        ] {
            self.ui.handle_event(event);
        }
        self.now = settle(&mut self.ui, self.now, &mut self.scene);
        self.ui.state().pressed
    }
}

#[test]
fn scrollbar_press_does_not_reach_row() {
    let mut scrolls = Lane::showing(40, false);
    let row = scrolls.row();

    assert!(scrolls.press(row.center()), "row did not take its press");

    let mut again = Lane::showing(40, false);
    let over_bar = Point::new(VIEW.width - 1.0, row.center().y);
    assert!(!again.press(over_bar), "scrollbar overlaps row: {row:?}");
}
