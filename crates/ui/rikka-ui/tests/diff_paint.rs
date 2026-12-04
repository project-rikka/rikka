use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use rikka_renderer::{Scene, SceneFrame};
use rikka_test_property::{Property, Source};
use rikka_theme::Theme;
use rikka_types::{Color, Modifiers, Point, Rect, ScrollDelta, Size, WindowView};
use rikka_ui::{
    Axis, Behavior, Element, Event, EventCtx, Layout, Length, PaintCtx, Quad, Rendering,
    ScrollSource, State, TextRun, TypedUi, View, Widget, can_retain, stats,
};

const VIEW: Size = Size::new(200.0, 150.0);

const ROW: f32 = 20.0;

#[derive(Widget)]
struct Probe {
    label: u32,
    painted: Rc<Cell<u32>>,
}

impl Widget for Probe {
    type State = ();

    fn layout(&self) -> Layout {
        Layout::row().size(Length::FILL, Length::px(ROW))
    }

    fn paint(&self, _state: &mut (), ctx: &mut PaintCtx<'_>) {
        self.painted.set(self.painted.get() + 1);
        let bounds = ctx.bounds();
        ctx.draw_quad(Quad::new(bounds).fill(Color::WHITE));
        ctx.draw_text(bounds, TextRun::new("row", 12.0), Color::BLACK);
    }

    fn same(&self, other: &Self) -> bool {
        self.label == other.label && Rc::ptr_eq(&self.painted, &other.painted)
    }
}

struct Column(Vec<Element>);

impl Widget for Column {
    type State = ();

    fn layout(&self) -> Layout {
        Layout::column().width(Length::FILL)
    }
}

impl View for Column {
    fn build(self) -> Element {
        let Column(children) = self;
        Element::with_children(Column(Vec::new()), children)
    }
}
struct Scroller(Element);

#[derive(Default)]
struct Scrolled {
    at: f32,
}

impl Widget for Scroller {
    type State = Scrolled;

    fn layout(&self) -> Layout {
        Layout::column()
            .scrolling(Axis::Vertical)
            .size(Length::FILL, Length::FILL)
    }

    fn event(&self, state: &mut Scrolled, event: &Event, ctx: &mut EventCtx<'_>) {
        if let Event::Scroll { delta, .. } = event {
            state.at = (state.at + delta.offset().y).max(0.0);
            ctx.request_paint();
            ctx.set_handled();
        }
    }

    fn behavior(&self, _state: &Scrolled) -> Behavior {
        Behavior::CLIPS
    }

    fn children_offset(&self, state: &Scrolled, _bounds: Rect, _content: Size) -> Point {
        Point::new(0.0, -state.at)
    }
}

impl View for Scroller {
    fn build(self) -> Element {
        let Scroller(content) = self;
        Element::with_children(Scroller(Element::empty()), vec![content])
    }
}

#[derive(Default, State)]
struct Rows {
    count: u32,
    changed: Option<u32>,
    painted: Rc<Cell<u32>>,
    other: Rc<Cell<u32>>,
}

fn rows(rows: &Rows) -> impl View {
    let probes = (0..rows.count)
        .map(|index| {
            let painted = match rows.changed == Some(index) {
                true => Rc::clone(&rows.other),
                false => Rc::clone(&rows.painted),
            };
            let label = match rows.changed == Some(index) {
                true => index + 1_000,
                false => index,
            };
            Probe { label, painted }.build()
        })
        .collect();
    Scroller(Column(probes).build())
}

fn open_ui(count: u32) -> (TypedUi<Rows>, Scene, Instant) {
    let mut ui = TypedUi::new(
        Rows {
            count,
            ..Rows::default()
        },
        rows,
        Theme::dark(),
    );
    ui.set_viewport(VIEW, 1.0);
    let mut scene = Scene::new();
    let now = Instant::now();
    ui.render(Rendering::new(&mut scene).with_time(now));
    scene.take_frame(&mut SceneFrame::default());
    (ui, scene, now)
}

#[test]
fn unchanged_node_is_not_repainted() {
    let (mut ui, mut scene, now) = open_ui(5);
    let painted = ui.state().painted.get();
    assert_eq!(painted, 5, "rows not painted exactly once");

    ui.update(|rows| rows.changed = Some(2));
    ui.render(Rendering::new(&mut scene).with_time(now + Duration::from_millis(16)));

    assert_eq!(ui.state().painted.get(), painted, "unchanged rows painted");
    assert_eq!(ui.state().other.get(), 1, "changed row not painted");
}

const SHELVED: u32 = 5;

const CHANGING: u32 = 2;

#[derive(Widget)]
struct Shelf {
    painted: Rc<Cell<u32>>,
    other: Rc<Cell<u32>>,
    keeping: Rc<RefCell<Vec<bool>>>,
}

#[derive(Default)]
struct Shelved {
    changed: bool,
}

impl Widget for Shelf {
    type State = Shelved;

    fn layout(&self) -> Layout {
        Layout::column().size(Length::FILL, Length::FILL)
    }

    fn event(&self, state: &mut Shelved, event: &Event, ctx: &mut EventCtx<'_>) {
        if let Event::Scroll { .. } = event {
            state.changed = true;
            ctx.handle().rebuild();
            ctx.set_handled();
        }
    }

    fn build(&self, state: &mut Shelved) -> Vec<Element> {
        self.keeping.borrow_mut().push(can_retain());
        (0..SHELVED)
            .map(|index| {
                let changing = state.changed && index == CHANGING;
                if can_retain() && !changing {
                    return Element::retained(index);
                }
                let (label, painted) = match changing {
                    true => (index + 1_000, &self.other),
                    false => (index, &self.painted),
                };
                Probe {
                    label,
                    painted: Rc::clone(painted),
                }
                .build()
                .keyed(index)
            })
            .collect()
    }

    fn same(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.painted, &other.painted)
            && Rc::ptr_eq(&self.other, &other.other)
            && Rc::ptr_eq(&self.keeping, &other.keeping)
    }
}

#[derive(Default, State)]
struct Shelving {
    painted: Rc<Cell<u32>>,
    other: Rc<Cell<u32>>,
    keeping: Rc<RefCell<Vec<bool>>>,
}

fn shelving(shelving: &Shelving) -> impl View {
    Shelf {
        painted: Rc::clone(&shelving.painted),
        other: Rc::clone(&shelving.other),
        keeping: Rc::clone(&shelving.keeping),
    }
}

#[test]
fn retained_child_repaints_on_theme_change() {
    let mut ui = TypedUi::new(Shelving::default(), shelving, Theme::dark());
    ui.set_viewport(VIEW, 1.0);
    let mut scene = Scene::new();
    let now = Instant::now();
    ui.render(Rendering::new(&mut scene).with_time(now));
    let painted = ui.state().painted.get();
    assert_eq!(painted, SHELVED, "rows not painted exactly once");
    let rows = |ui: &TypedUi<Shelving>| ui.dump().matches("Probe").count();

    let before = stats::snapshot();
    scroll_shelf(&mut ui);
    ui.render(Rendering::new(&mut scene).with_time(now + Duration::from_millis(16)));
    let spent = stats::snapshot().since(before);

    assert_eq!(
        spent.retained,
        u64::from(SHELVED - 1),
        "unchanged rows not kept"
    );
    assert_eq!(spent.reconciled, 1, "unchanged rows reconciled");
    assert_eq!(ui.state().painted.get(), painted, "kept rows painted");
    assert_eq!(ui.state().other.get(), 1, "changed row not painted");
    assert_eq!(rows(&ui), SHELVED as usize, "rows missing");

    ui.set_theme(Theme::light());
    ui.render(Rendering::new(&mut scene).with_time(now + Duration::from_millis(32)));

    assert_eq!(
        ui.state().painted.get(),
        painted + SHELVED - 1,
        "kept rows rebuilt on theme change"
    );
    assert_eq!(ui.state().other.get(), 2, "changed row not repainted");
    assert_eq!(rows(&ui), SHELVED as usize, "rows missing");
    assert_eq!(
        *ui.state().keeping.borrow(),
        [false, true, false],
        "children kept across theme change"
    );
}

const PORTAL: f32 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Hosting {
    window: u8,
    view: Rect,
    glass: Option<Rect>,
    ink: bool,
}

struct Portal(Hosting);

impl Widget for Portal {
    type State = ();

    fn layout(&self) -> Layout {
        Layout::row().size(Length::FILL, Length::px(PORTAL))
    }

    fn paint(&self, _state: &mut (), ctx: &mut PaintCtx<'_>) {
        let Portal(hosting) = self;
        ctx.draw_window(WindowView::new(
            format!("window {}", hosting.window),
            hosting.view,
        ));
        if let Some(glass) = hosting.glass {
            ctx.glass(glass);
        }
        if hosting.ink {
            ctx.draw_quad(Quad::new(Rect::new(0.0, 0.0, 4.0, 4.0)).fill(Color::WHITE));
        }
    }

    fn same(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

#[derive(State)]
struct Hosted {
    portals: Vec<Hosting>,
}

fn hosted(hosted: &Hosted) -> impl View {
    Column(
        hosted
            .portals
            .iter()
            .map(|hosting| Element::new(Portal(*hosting)))
            .collect(),
    )
}

fn area(source: &mut Source) -> Rect {
    Rect::new(
        f32::from(source.int(-40..=180i16)),
        f32::from(source.int(-20..=40i16)),
        f32::from(source.int(0..=120u8)),
        f32::from(source.int(0..=80u8)),
    )
}

fn hosting(source: &mut Source) -> Hosting {
    Hosting {
        window: source.int(0..=3u8),
        view: area(source),
        glass: source.bool().then(|| area(source)),
        ink: source.bool(),
    }
}

#[derive(Debug)]
enum Change {
    Move { portal: usize, by: Point },
    Replace { portal: usize, with: Hosting },
    Insert { at: usize, with: Hosting },
    Remove { portal: usize },
}

#[derive(Debug)]
struct Hostings {
    scale: f32,
    first: Vec<Hosting>,
    changes: Vec<Change>,
}

fn hostings(source: &mut Source) -> Hostings {
    Hostings {
        scale: source.pick(&[1.0, 1.5, 2.0]),
        first: source.vec(0..=3, hosting),
        changes: source.vec(1..=12, |source| {
            let portal = source.below(4);
            match source.below(5) {
                0 => Change::Replace {
                    portal,
                    with: hosting(source),
                },
                1 => Change::Insert {
                    at: portal,
                    with: hosting(source),
                },
                2 => Change::Remove { portal },
                _ => Change::Move {
                    portal,
                    by: Point::new(
                        f32::from(source.int(-60..=60i8)),
                        f32::from(source.int(-30..=30i8)),
                    ),
                },
            }
        }),
    }
}

fn change(portals: &mut Vec<Hosting>, change: &Change) {
    let len = portals.len();
    match *change {
        Change::Move { portal, by } if portal < len => {
            let view = &mut portals[portal].view;
            *view = Rect::new(
                view.x() + by.x,
                view.y() + by.y,
                view.width(),
                view.height(),
            );
        }
        Change::Replace { portal, with } if portal < len => portals[portal] = with,
        Change::Insert { at, with } => portals.insert(at.min(len), with),
        Change::Remove { portal } if portal < len => {
            portals.remove(portal);
        }
        Change::Move { .. } | Change::Replace { .. } | Change::Remove { .. } => {}
    }
}

type Seen = (Vec<(String, Rect)>, Vec<Rect>);

fn seen(ui: &TypedUi<Hosted>) -> Seen {
    let screen = Rect::new(0.0, 0.0, VIEW.width, VIEW.height);
    let windows = ui
        .windows()
        .iter()
        .filter_map(|view| {
            let shown = view.rect.intersection(&screen)?;
            Some((view.window.to_string(), shown))
        })
        .collect();
    let glass = ui
        .glass()
        .iter()
        .filter_map(|pane| pane.rect.intersection(&screen))
        .collect();
    (windows, glass)
}

#[test]
fn changed_hosted_outputs_always_produce_a_frame() {
    Property::new().check(hostings, |hostings| {
        let mut ui = TypedUi::new(
            Hosted {
                portals: hostings.first,
            },
            hosted,
            Theme::dark(),
        );
        ui.set_background(Some(Color::TRANSPARENT));
        ui.set_viewport(VIEW, hostings.scale);
        let mut scene = Scene::new();
        let mut frame = SceneFrame::default();
        let mut now = Instant::now();
        ui.render(Rendering::new(&mut scene).with_time(now));
        scene.take_frame(&mut frame);
        let mut presented = seen(&ui);
        for (at, changed) in hostings.changes.iter().enumerate() {
            ui.update(|hosted| change(&mut hosted.portals, changed));
            now += Duration::from_millis(16);
            ui.render(Rendering::new(&mut scene).with_time(now));
            let current = seen(&ui);
            if current != presented {
                assert!(
                    scene.has_changes(),
                    "change {at} ({changed:?}) moved hosted outputs without a frame"
                );
            }
            scene.take_frame(&mut frame);
            presented = current;
        }
    });
}

fn scroll_shelf(ui: &mut TypedUi<Shelving>) {
    ui.handle_event(Event::Scroll {
        source: ScrollSource::Wheel,
        position: Point::new(VIEW.width / 2.0, ROW * (CHANGING as f32 + 0.5)),
        delta: ScrollDelta::from_offset(Point::new(0.0, ROW)),
        modifiers: Modifiers::NONE,
    });
}
