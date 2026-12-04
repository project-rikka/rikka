use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::time::{Duration, Instant};

use rikka_renderer::Scene;
use rikka_test_property::{Property, Source};
use rikka_theme::Theme;
use rikka_types::{Modifiers, Point, Size};
use rikka_ui::*;
use rikka_widgets::*;

const VIEW: Size = Size::new(500.0, 400.0);
const ITEMS: usize = 300;
const ITEM: f32 = 200.0;
const SETTLE_FRAMES: usize = 8;

#[derive(Debug, Default)]
struct Built {
    requested: Vec<usize>,
}

impl Built {
    fn window(&self) -> (usize, usize) {
        let first = self.requested.iter().copied().min().unwrap_or(0);
        let last = self.requested.iter().copied().max().unwrap_or(0);
        (first, last)
    }
}

#[derive(State)]
struct Feed {
    follow: bool,
    built: Rc<RefCell<Built>>,
}

impl Feed {
    fn new(follow: bool) -> Feed {
        Feed {
            follow,
            built: Rc::new(RefCell::new(Built::default())),
        }
    }
}

fn feed_view(feed: &Feed) -> Element {
    let built = Rc::clone(&feed.built);
    lazy_column(ITEMS, move |slot| {
        let index = slot.index;
        built.borrow_mut().requested.push(index);
        container(text(format!("item {index}")))
            .height(Length::px(ITEM))
            .fill_width()
    })
    .estimate(Length::px(ITEM))
    .follow(feed.follow)
    .fill()
    .build()
}

fn framed<S: State>(
    ui: &mut TypedUi<S>,
    now: Instant,
    scene: &mut Scene,
    frames: usize,
) -> Instant {
    let mut now = now;
    for _ in 0..frames {
        now += Duration::from_millis(200);
        ui.request_frame();
        ui.render(Rendering::new(scene).with_time(now));
    }
    now
}

fn open_feed(follow: bool) -> (TypedUi<Feed>, Scene, Instant) {
    let mut scene = Scene::new();
    let mut ui = TypedUi::new(Feed::new(follow), feed_view, Theme::dark());
    ui.set_viewport(VIEW, 1.0);
    let now = framed(&mut ui, Instant::now(), &mut scene, SETTLE_FRAMES);
    (ui, scene, now)
}

fn scrolled<S: State>(ui: &mut TypedUi<S>, steps: usize, down: f32) {
    for _ in 0..steps {
        ui.handle_event(Event::Scroll {
            source: ScrollSource::Wheel,
            position: Point::new(250.0, 200.0),
            delta: ScrollDelta::from_offset(Point::new(0.0, down)),
            modifiers: Modifiers::NONE,
        });
    }
}

fn watched(ui: &TypedUi<Feed>) -> Rc<RefCell<Built>> {
    Rc::clone(&ui.state().built)
}

#[test]
fn only_visible_items_are_built() {
    let (ui, _scene, _now) = open_feed(false);
    let (_, last) = watched(&ui).borrow().window();

    assert!(last < 10, "built up to {last}, expected about one screen");
}

#[test]
fn scrolling_builds_revealed_items() {
    let (mut ui, mut scene, now) = open_feed(false);
    let built = watched(&ui);
    built.borrow_mut().requested.clear();

    scrolled(&mut ui, 10, 400.0);
    framed(&mut ui, now, &mut scene, SETTLE_FRAMES);

    let reached = (10.0 * 400.0 / ITEM) as usize;
    let log = built.borrow();
    assert!(
        log.requested.contains(&reached),
        "{:?} never reached item {reached}",
        log.window()
    );
    assert!(!log.requested.contains(&(ITEMS - 1)), "unreached end built");
}

#[derive(Debug, Default)]
struct Seen {
    painted: RefCell<Vec<(usize, Point)>>,
}

struct Marker {
    index: usize,
    seen: Rc<Seen>,
    width: rikka_ui::Length,
    height: f32,
}

impl rikka_ui::Widget for Marker {
    type State = ();

    fn layout(&self) -> rikka_ui::Layout {
        rikka_ui::Layout::row().size(self.width, rikka_ui::Length::px(self.height))
    }

    fn paint(&self, (): &mut (), ctx: &mut rikka_ui::PaintCtx<'_>) {
        self.seen
            .painted
            .borrow_mut()
            .push((self.index, ctx.bounds().origin));
    }
}

const GUESS: f32 = 120.0;
const SHORT: f32 = 70.0;
const LONG: f32 = 520.0;

fn tall(index: usize, contents: u64) -> f32 {
    match (index as u64 + contents) % 4 {
        0 => LONG,
        _ => SHORT,
    }
}

#[derive(State)]
struct Talk {
    contents: u64,
    count: usize,
    looking: Option<usize>,
    away: bool,
    place: Place,
    seen: Rc<Seen>,
}

fn talk_view(talk: &Talk) -> Element {
    if talk.away {
        return container(spacer()).fill().build();
    }
    let seen = Rc::clone(&talk.seen);
    let contents = talk.contents;
    lazy_column(talk.count, move |slot| {
        Element::new(Marker {
            index: slot.index,
            seen: Rc::clone(&seen),
            width: rikka_ui::Length::FILL,
            height: tall(slot.index, contents),
        })
    })
    .estimate(Length::px(GUESS))
    .follow(true)
    .shows(contents)
    .focus(talk.looking)
    .place(&talk.place)
    .fill()
    .build()
}

struct Talking {
    ui: TypedUi<Talk>,
    scene: Scene,
    now: Instant,
    seen: Rc<Seen>,
}

impl Talking {
    fn new(count: usize) -> Talking {
        let seen = Rc::new(Seen::default());
        let mut ui = TypedUi::new(
            Talk {
                contents: 1,
                count,
                looking: None,
                away: false,
                place: Place::new(),
                seen: Rc::clone(&seen),
            },
            talk_view,
            Theme::dark(),
        );
        ui.set_viewport(VIEW, 1.0);
        let mut talking = Talking {
            ui,
            scene: Scene::new(),
            now: Instant::now(),
            seen,
        };
        talking.rests();
        talking
    }

    fn rests(&mut self) {
        self.now = framed(&mut self.ui, self.now, &mut self.scene, SETTLE_FRAMES);
        self.draws();
    }

    fn draws(&mut self) {
        self.seen.painted.borrow_mut().clear();
        self.now = framed(&mut self.ui, self.now, &mut self.scene, 1);
    }

    fn arrives(&mut self, blocks: usize) {
        self.ui.update(|talk| talk.count += blocks);
        self.rests();
    }

    fn foot(&self) -> Option<f32> {
        let talk = self.ui.state();
        let last = talk.count - 1;
        self.seen
            .painted
            .borrow()
            .iter()
            .find(|(index, _)| *index == last)
            .map(|(index, at)| at.y + tall(*index, talk.contents))
    }

    fn ended(&self) -> bool {
        self.foot()
            .is_some_and(|foot| (foot - VIEW.height).abs() < 2.0)
    }

    fn painted(&self) -> Vec<(usize, f32)> {
        let ended: BTreeMap<usize, f32> = self
            .seen
            .painted
            .borrow()
            .iter()
            .map(|(index, at)| (*index, at.y))
            .collect();
        ended.into_iter().collect()
    }
}

const ROW: f32 = 20.0;
const NAMES: u64 = 16;
const MOST_ROWS: usize = 12;
const FRAME: Duration = Duration::from_millis(16);
const LEAP: f32 = 16.0;

#[derive(Clone, Copy, Debug)]
struct Drawn {
    name: u64,
    painter: u64,
    at: f32,
}

#[derive(Default)]
struct Painters {
    drawn: RefCell<Vec<Drawn>>,
    count: Cell<u64>,
}

struct NamedRow {
    name: u64,
    painters: Rc<Painters>,
}

impl Widget for NamedRow {
    type State = Option<u64>;

    fn layout(&self) -> Layout {
        Layout::row().size(Length::FILL, Length::px(ROW))
    }

    fn paint(&self, painter: &mut Option<u64>, ctx: &mut PaintCtx<'_>) {
        let painter = *painter.get_or_insert_with(|| {
            let next = self.painters.count.get() + 1;
            self.painters.count.set(next);
            next
        });
        if ctx.visible().height() > 0.5 {
            self.painters.drawn.borrow_mut().push(Drawn {
                name: self.name,
                painter,
                at: ctx.bounds().y(),
            });
        }
    }
}

#[derive(State)]
struct Results {
    names: Vec<u64>,
    rearrange: Rearrange,
    measured: bool,
    painters: Rc<Painters>,
}

fn results_view(results: &Results) -> Element {
    let painters = Rc::clone(&results.painters);
    let names: Rc<[u64]> = results.names.clone().into();
    let drawn = Rc::clone(&names);
    let column = lazy_column(names.len(), move |slot| {
        let name = drawn[slot.index];
        Element::new(NamedRow {
            name,
            painters: Rc::clone(&painters),
        })
    })
    .named(move |index| names[index])
    .rearrange(results.rearrange);
    let column = match results.measured {
        true => column.estimate(Length::px(ROW)),
        false => column.uniform(Length::px(ROW)),
    };
    column.fill().build()
}

#[derive(Debug)]
struct Rearranging {
    rearrange: Rearrange,
    measured: bool,
    first: Vec<u64>,
    changes: Vec<(usize, Vec<u64>)>,
}

fn named_rows(source: &mut Source) -> Vec<u64> {
    let mut names: Vec<u64> = source.subsequence(&(0..NAMES).collect::<Vec<_>>());
    source.shuffle(&mut names);
    names.truncate(MOST_ROWS);
    names
}

fn rearranging(source: &mut Source) -> Rearranging {
    Rearranging {
        rearrange: source.pick(&[Rearrange::Glide, Rearrange::Ride, Rearrange::Settle]),
        measured: source.bool(),
        first: named_rows(source),
        changes: source.vec(1..=4, |source| (source.int(0..=6usize), named_rows(source))),
    }
}

struct Showing {
    ui: TypedUi<Results>,
    scene: Scene,
    now: Instant,
    painters: Rc<Painters>,
    owners: HashMap<u64, u64>,
}

impl Showing {
    fn frame(&mut self, by: Duration) -> HashMap<u64, Drawn> {
        self.painters.drawn.borrow_mut().clear();
        self.now += by;
        self.ui.request_frame();
        self.ui
            .render(Rendering::new(&mut self.scene).with_time(self.now));
        let mut last: HashMap<u64, Drawn> = HashMap::new();
        for drawn in self.painters.drawn.borrow().iter() {
            let owner = *self.owners.entry(drawn.painter).or_insert(drawn.name);
            assert_eq!(
                owner, drawn.name,
                "row {owner}'s state shows row {}",
                drawn.name
            );
            last.insert(drawn.painter, *drawn);
        }
        last.into_values()
            .map(|drawn| (drawn.name, drawn))
            .collect()
    }

    fn rests(&mut self) -> HashMap<u64, Drawn> {
        (0..SETTLE_FRAMES)
            .map(|_| self.frame(Duration::from_millis(200)))
            .last()
            .unwrap_or_default()
    }
}

fn assert_settled(names: &[u64], shown: &HashMap<u64, Drawn>) {
    let mut order: Vec<(u64, i32)> = shown
        .values()
        .map(|drawn| (drawn.name, drawn.at.round() as i32))
        .collect();
    order.sort_by_key(|&(_, at)| at);
    let expected: Vec<(u64, i32)> = names
        .iter()
        .enumerate()
        .map(|(index, name)| (*name, (index as f32 * ROW) as i32))
        .collect();
    assert_eq!(order, expected, "settled rows");
}

#[test]
fn rearranged_rows_keep_their_own_content() {
    Property::new().cases(32).check(rearranging, |case| {
        let painters = Rc::new(Painters::default());
        let results = Results {
            names: case.first.clone(),
            rearrange: case.rearrange,
            measured: case.measured,
            painters: Rc::clone(&painters),
        };
        let mut ui = TypedUi::new(results, results_view, Theme::dark());
        ui.set_viewport(VIEW, 1.0);
        let mut showing = Showing {
            ui,
            scene: Scene::new(),
            now: Instant::now(),
            painters,
            owners: HashMap::new(),
        };
        let mut drawn = showing.rests();
        assert_settled(&case.first, &drawn);
        let mut names = case.first.clone();
        for (waited, next) in case.changes {
            for _ in 0..waited {
                drawn = showing.frame(FRAME);
            }
            let before = std::mem::replace(&mut names, next.clone());
            showing.ui.update(|results| results.names = next);
            for frame in 0..3 {
                let shown = showing.frame(FRAME);
                for now in shown
                    .values()
                    .filter(|_| case.rearrange == Rearrange::Glide)
                {
                    let listed = names.contains(&now.name);
                    let kept = listed && (frame > 0 || before.contains(&now.name));
                    if let Some(was) = drawn.get(&now.name).filter(|_| kept) {
                        assert_eq!(
                            now.painter, was.painter,
                            "row {} lost its state at frame {frame}",
                            now.name
                        );
                    }
                    let place = names.iter().position(|name| *name == now.name);
                    let place = place.unwrap_or_else(|| {
                        panic!("removed row {} drawn at frame {frame}", now.name)
                    });
                    match drawn.get(&now.name).filter(|_| kept) {
                        Some(was) if frame == 0 => assert!(
                            (now.at - was.at).abs() < LEAP,
                            "kept row {} leapt from {} to {} at frame {frame}",
                            now.name,
                            was.at,
                            now.at
                        ),
                        None if frame == 0 && !kept => assert!(
                            (now.at - place as f32 * ROW).abs() < 0.5,
                            "new row {} arrived at {} away from its place",
                            now.name,
                            now.at
                        ),
                        _ => {}
                    }
                }
                drawn = shown;
            }
        }
        assert_settled(&names, &showing.rests());
    });
}

#[test]
fn bottom_follows_appended_items() {
    let mut talking = Talking::new(200);
    talking.arrives(10);

    assert!(
        talking.ended(),
        "append left bottom view behind: {:?}",
        talking.painted()
    );
}
