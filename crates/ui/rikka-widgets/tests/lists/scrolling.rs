use rikka_types::{Modifiers, PointerButton};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use rikka_renderer::Scene;
use rikka_test_property::{Property, Source};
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
    place: Place,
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
    .place(&laned.place)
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
                place: Place::new(),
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

    fn drag(&mut self, from: Point, to: Point) {
        for event in [
            Event::PointerMoved(from),
            Event::PointerPressed {
                position: from,
                button: PointerButton::Primary,
                modifiers: Modifiers::NONE,
            },
            Event::PointerMoved(to),
            Event::PointerReleased {
                position: to,
                button: PointerButton::Primary,
                modifiers: Modifiers::NONE,
            },
        ] {
            self.ui.handle_event(event);
        }
        self.now = settle(&mut self.ui, self.now, &mut self.scene);
    }
}

const FEED: Size = Size::new(600.0, 500.0);
const FRAME: Duration = Duration::from_millis(16);
const SETTLE_FRAMES: usize = 60;
const OPENING_ROWS: usize = 40;
const HEIGHTS: [f32; 6] = [40.0, 260.0, 90.0, 700.0, 30.0, 150.0];
const NOTICED: f32 = 4.0;
const ESTIMATE: f32 = 120.0;
const GLIDE_ROOMS: f32 = 2.0;

#[derive(Default)]
struct Tops(RefCell<HashMap<usize, f32>>);

struct Row {
    index: usize,
    height: f32,
    tops: Rc<Tops>,
}

impl Widget for Row {
    type State = ();

    fn behavior(&self, _state: &()) -> Behavior {
        Behavior::PAINTS_OFFSCREEN | Behavior::TRACKS_PLACE
    }

    fn layout(&self) -> Layout {
        Layout::row().size(Length::FILL, Length::px(self.height))
    }

    fn paint(&self, (): &mut (), ctx: &mut PaintCtx<'_>) {
        self.tops
            .0
            .borrow_mut()
            .insert(self.index, ctx.bounds().y());
    }
}

#[derive(State)]
struct Chat {
    lazy: bool,
    grown: Vec<f32>,
    tops: Rc<Tops>,
}

impl Chat {
    fn height(&self, index: usize) -> f32 {
        HEIGHTS[index % HEIGHTS.len()] + self.grown[index]
    }
}

fn chat_view(chat: &Chat) -> Element {
    let tops = Rc::clone(&chat.tops);
    let heights: Vec<f32> = (0..chat.grown.len())
        .map(|index| chat.height(index))
        .collect();
    let row = move |index: usize| {
        Element::new(Row {
            index,
            height: heights[index],
            tops: Rc::clone(&tops),
        })
    };
    let count = chat.grown.len();
    match chat.lazy {
        true => lazy_column(count, move |slot| row(slot.index))
            .padding(Space::LOOSE)
            .estimate(Length::px(ESTIMATE))
            .follow(true)
            .fill()
            .build(),
        false => scrollable(column_of((0..count).map(row)).padding(Space::LOOSE))
            .follow(true)
            .fill()
            .build(),
    }
}

#[derive(Clone, Copy, Debug)]
enum Growth {
    Tail(f32),
    Rows(usize),
}

#[derive(Debug)]
struct Following {
    lazy: bool,
    growths: Vec<(Growth, usize)>,
    nudge: Option<(f32, usize, f32)>,
}

fn growth(source: &mut Source) -> Growth {
    match source.below(4) {
        0 => Growth::Rows(source.int(1..=12usize)),
        _ => Growth::Tail(f32::from(source.int(1..=800u16))),
    }
}

fn following(source: &mut Source) -> Following {
    let lazy = source.bool();
    Following {
        lazy,
        growths: source.vec(1..=5, |source| {
            (growth(source), source.int(0..=SETTLE_FRAMES))
        }),
        nudge: (!lazy && source.bool()).then(|| {
            (
                f32::from(source.int(1..=800u16)),
                source.int(0..=4usize),
                f32::from(source.int(1..=200u16)),
            )
        }),
    }
}

struct Feed {
    ui: TypedUi<Chat>,
    scene: Scene,
    now: Instant,
    bottom: f32,
}

impl Feed {
    fn open(lazy: bool) -> Feed {
        let chat = Chat {
            lazy,
            grown: vec![0.0; OPENING_ROWS],
            tops: Rc::default(),
        };
        let mut ui = TypedUi::new(chat, chat_view, Theme::dark());
        ui.set_viewport(FEED, 1.0);
        let mut feed = Feed {
            ui,
            scene: Scene::new(),
            now: Instant::now(),
            bottom: 0.0,
        };
        feed.rests();
        feed.bottom = feed.foot().expect("last row shown");
        feed
    }

    fn frame(&mut self) {
        self.now += FRAME;
        self.ui.request_frame();
        self.ui
            .render(Rendering::new(&mut self.scene).with_time(self.now));
    }

    fn rests(&mut self) {
        for _ in 0..SETTLE_FRAMES {
            self.frame();
        }
    }

    fn in_view(&self) -> usize {
        let chat = self.ui.state();
        let tops = chat.tops.0.borrow();
        tops.iter()
            .filter(|&(&index, &top)| top < FEED.height && top + chat.height(index) > 0.0)
            .map(|(&index, _)| index)
            .min()
            .expect("a row in view")
    }

    fn top(&self, index: usize) -> Option<f32> {
        self.ui.state().tops.0.borrow().get(&index).copied()
    }

    fn last(&self) -> usize {
        self.ui.state().grown.len() - 1
    }

    fn foot(&self) -> Option<f32> {
        let chat = self.ui.state();
        self.top(self.last())
            .map(|top| top + chat.height(self.last()))
    }

    fn grows(&mut self, growth: Growth) {
        let lag = self.foot().map_or(f32::INFINITY, |foot| foot - self.bottom);
        let first = self.last() + 1;
        self.ui.update(|chat| match growth {
            Growth::Tail(by) => *chat.grown.last_mut().expect("rows") += by,
            Growth::Rows(rows) => chat.grown.resize(chat.grown.len() + rows, 0.0),
        });
        self.frame();
        let travel = lag
            + match growth {
                Growth::Tail(by) => by,
                Growth::Rows(rows) => (first..first + rows)
                    .map(|index| self.ui.state().height(index).max(ESTIMATE))
                    .sum(),
            };
        let noticed = match growth {
            Growth::Tail(by) => by >= NOTICED,
            Growth::Rows(_) => true,
        };
        let glides = noticed && travel < GLIDE_ROOMS * FEED.height;
        if let Some(foot) = self.foot().filter(|_| glides) {
            assert!(
                foot > self.bottom + 0.5,
                "{growth:?} leapt: foot at {foot} on the first frame, bottom {}",
                self.bottom
            );
        }
    }

    fn assert_within_end(&self) {
        if let Some(foot) = self.foot() {
            assert!(
                foot >= self.bottom - 1.0,
                "scrolled past the end: foot at {foot}, bottom {}",
                self.bottom
            );
        }
    }
}

#[test]
fn following_glides_to_the_end_and_yields_to_the_reader() {
    Property::new().cases(24).check(following, |following| {
        let mut feed = Feed::open(following.lazy);
        for (growth, waited) in following.growths {
            feed.grows(growth);
            for _ in 0..waited {
                feed.frame();
                feed.assert_within_end();
            }
        }
        let Some((growth, waited, up)) = following.nudge else {
            feed.rests();
            let foot = feed.foot();
            assert!(
                foot.is_some_and(|foot| (foot - feed.bottom).abs() < 1.0),
                "rested with the foot at {foot:?}, bottom {}",
                feed.bottom
            );
            return;
        };
        feed.grows(Growth::Tail(growth));
        for _ in 0..waited {
            feed.frame();
        }
        let reading = feed.in_view();
        let read = feed.top(reading).expect("row in view");
        feed.ui.handle_event(Event::Scroll {
            source: ScrollSource::Wheel,
            position: Point::new(FEED.width / 2.0, FEED.height / 2.0),
            delta: ScrollDelta::from_offset(Point::new(0.0, -up)),
            modifiers: Modifiers::NONE,
        });
        for frame in 0..SETTLE_FRAMES {
            feed.frame();
            let now = feed.top(reading).unwrap_or(f32::INFINITY);
            assert!(
                now >= read - 1.0,
                "scrolling up by {up} raised row {reading} from {read} to {now} at frame {frame}"
            );
        }
        let rested = feed.top(reading).unwrap_or(f32::INFINITY);
        assert!(
            rested > read + 0.5,
            "scrolling up by {up} left row {reading} at {read}"
        );
    });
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

#[test]
fn scrollbar_grabs_across_its_whole_lane() {
    for inset in [0.5, 5.0, scroll::bar::LANE - 0.5] {
        let mut lane = Lane::showing(40, false);
        let x = VIEW.width - inset;

        lane.drag(Point::new(x, 12.0), Point::new(x, 150.0));

        assert!(
            lane.ui.state().place.get().offset > 0.0,
            "thumb not grabbed {inset} px from the edge"
        );
        assert!(!lane.ui.state().pressed, "row took the thumb drag");
    }
}
