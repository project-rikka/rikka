use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use rikka_renderer::{Scene, SceneFrame};
use rikka_test_property::{Property, Source};
use rikka_theme::Theme;
use rikka_types::{Color, Modifiers, Point, PointerButton, Rect, ScrollDelta, Size, WindowView};
use rikka_ui::{
    Axis, Behavior, Element, Event, EventCtx, Layout, Length, NodeHandle, PaintCtx, Quad,
    Rendering, ScrollSource, State, TextRun, TypedUi, View, Widget, can_retain, stats,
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

struct Gap(f32);

impl Widget for Gap {
    type State = ();

    fn layout(&self) -> Layout {
        Layout::row().size(Length::FILL, Length::px(self.0))
    }

    fn same(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

struct Lifted;

impl Widget for Lifted {
    type State = ();

    fn layout(&self) -> Layout {
        Layout::row().size(Length::FILL, Length::px(ROW))
    }

    fn paint(&self, _state: &mut (), ctx: &mut PaintCtx<'_>) {
        ctx.glass_with_shadow(ctx.bounds());
    }

    fn same(&self, _other: &Self) -> bool {
        true
    }
}

#[derive(State)]
struct Lifting {
    gap: f32,
}

fn lifting(lifting: &Lifting) -> impl View {
    Column(vec![Element::new(Gap(lifting.gap)), Element::new(Lifted)])
}

#[test]
fn moved_pane_takes_its_shadow_along() {
    let mut ui = TypedUi::new(Lifting { gap: 10.0 }, lifting, Theme::dark());
    ui.set_background(Some(Color::TRANSPARENT));
    ui.set_viewport(VIEW, 1.0);
    let mut scene = Scene::new();
    let now = Instant::now();
    ui.render(Rendering::new(&mut scene).with_time(now));
    for (frame, gap) in [40.0, 5.0].into_iter().enumerate() {
        ui.update(|lifting| lifting.gap = gap);
        let at = now + Duration::from_millis(16 * (frame as u64 + 1));
        ui.render(Rendering::new(&mut scene).with_time(at));
        let pane = Rect::new(0.0, gap, VIEW.width, ROW);
        assert_eq!(ui.glass()[0].rect, pane);
        assert_eq!(ui.shadow_casters()[0].rect, pane);
    }
}

const LINES: usize = 70;

const LINE_CELLS: usize = 3;

const FIXED_LINE: f32 = 72.0;

#[derive(Clone, Debug)]
struct Model {
    fixed: Vec<bool>,
    heights: Vec<Vec<u8>>,
    tints: Vec<[u8; LINE_CELLS]>,
    scroll: u16,
}

#[derive(Debug, Default)]
struct Live {
    model: Option<Model>,
    cells: HashMap<(usize, usize), NodeHandle>,
    lines: HashMap<usize, NodeHandle>,
    pane: Option<NodeHandle>,
    hits: Vec<(usize, usize)>,
}

impl Live {
    fn model(&self) -> &Model {
        self.model.as_ref().expect("live model")
    }
}

type Shared = Rc<RefCell<Live>>;

struct Pane(Shared);

impl Widget for Pane {
    type State = ();

    fn layout(&self) -> Layout {
        Layout::column()
            .scrolling(Axis::Vertical)
            .size(Length::FILL, Length::FILL)
    }

    fn behavior(&self, (): &()) -> Behavior {
        Behavior::CLIPS
    }

    fn paint(&self, (): &mut (), ctx: &mut PaintCtx<'_>) {
        self.0.borrow_mut().pane = Some(ctx.handle());
    }

    fn children_offset(&self, (): &(), _bounds: Rect, _content: Size) -> Point {
        Point::new(0.0, -f32::from(self.0.borrow().model().scroll))
    }
}

#[derive(Widget)]
struct Line {
    line: usize,
    live: Shared,
}

impl Widget for Line {
    type State = ();

    fn layout(&self) -> Layout {
        match self.live.borrow().model().fixed[self.line] {
            true => Layout::column().size(Length::px(VIEW.width), Length::px(FIXED_LINE)),
            false => Layout::column().width(Length::FILL),
        }
    }

    fn build(&self, (): &mut ()) -> Vec<Element> {
        let mut live = self.live.borrow_mut();
        live.lines.insert(self.line, NodeHandle::current());
        live.model().heights[self.line]
            .iter()
            .enumerate()
            .map(|(index, &height)| {
                Element::new(Mark {
                    line: self.line,
                    index,
                    height,
                    live: Rc::clone(&self.live),
                })
            })
            .collect()
    }

    fn same(&self, other: &Self) -> bool {
        self.line == other.line && Rc::ptr_eq(&self.live, &other.live)
    }
}

#[derive(Widget)]
struct Mark {
    line: usize,
    index: usize,
    height: u8,
    live: Shared,
}

impl Widget for Mark {
    type State = ();

    fn layout(&self) -> Layout {
        Layout::row()
            .size(Length::FILL, Length::px(f32::from(self.height)))
            .shrink(0.0)
    }

    fn paint(&self, (): &mut (), ctx: &mut PaintCtx<'_>) {
        let mut live = self.live.borrow_mut();
        live.cells.insert((self.line, self.index), ctx.handle());
        let tint = live.model().tints[self.line][self.index];
        let bounds = ctx.bounds();
        let ink = Rect::new(bounds.x(), bounds.y(), f32::from(tint), bounds.height());
        ctx.draw_quad(Quad::new(ink).fill(Color::WHITE));
    }

    fn event(&self, (): &mut (), event: &Event, _ctx: &mut EventCtx<'_>) {
        if let Event::PointerPressed { .. } = event {
            self.live.borrow_mut().hits.push((self.line, self.index));
        }
    }

    fn same(&self, other: &Self) -> bool {
        (self.line, self.index, self.height) == (other.line, other.index, other.height)
            && Rc::ptr_eq(&self.live, &other.live)
    }
}

#[derive(State)]
struct Lines {
    live: Shared,
}

fn lines(lines: &Lines) -> Element {
    let column = Column(
        (0..LINES)
            .map(|line| {
                Line {
                    line,
                    live: Rc::clone(&lines.live),
                }
                .build()
            })
            .collect(),
    );
    Element::with_children(Pane(Rc::clone(&lines.live)), vec![column.build()])
}

#[derive(Debug)]
enum Step {
    Tint { line: usize, index: usize, tint: u8 },
    Reshape { line: usize, heights: Vec<u8> },
    Scroll { to: u16 },
}

#[derive(Debug)]
struct Session {
    model: Model,
    steps: Vec<(Step, Point)>,
}

fn heights(source: &mut Source) -> Vec<u8> {
    source.vec(0..=LINE_CELLS, |source| source.int(0..=24u8))
}

fn session(source: &mut Source) -> Session {
    let model = Model {
        fixed: (0..LINES).map(|_| source.chance(0.3)).collect(),
        heights: (0..LINES).map(|_| heights(source)).collect(),
        tints: (0..LINES)
            .map(|_| [(); LINE_CELLS].map(|()| source.int(1..=60u8)))
            .collect(),
        scroll: 0,
    };
    let steps = source.vec(1..=16, |source| {
        let line = source.below(LINES);
        let step = match source.below(3) {
            0 => Step::Tint {
                line,
                index: source.below(LINE_CELLS),
                tint: source.int(1..=60u8),
            },
            1 => Step::Reshape {
                line,
                heights: heights(source),
            },
            _ => Step::Scroll {
                to: source.int(0..=1_600u16),
            },
        };
        let probe = Point::new(
            f32::from(source.int(0..=VIEW.width as u16)),
            f32::from(source.int(0..=VIEW.height as u16)),
        );
        (step, probe)
    });
    Session { model, steps }
}

fn open_lines(model: &Model, now: Instant) -> (TypedUi<Lines>, Shared, Scene) {
    let live = Rc::new(RefCell::new(Live {
        model: Some(model.clone()),
        ..Live::default()
    }));
    let mut ui = TypedUi::new(
        Lines {
            live: Rc::clone(&live),
        },
        lines,
        Theme::dark(),
    );
    ui.set_viewport(VIEW, 1.0);
    let mut scene = Scene::new();
    ui.render(Rendering::new(&mut scene).with_time(now));
    (ui, live, scene)
}

fn take(live: &Shared, step: &Step) {
    let mut live = live.borrow_mut();
    let Live {
        model,
        cells,
        lines,
        pane,
        ..
    } = &mut *live;
    let model = model.as_mut().expect("live model");
    match *step {
        Step::Tint { line, index, tint } => {
            if index < model.heights[line].len() {
                model.tints[line][index] = tint;
                if let Some(handle) = cells.get(&(line, index)) {
                    handle.repaint();
                }
            }
        }
        Step::Reshape { line, ref heights } => {
            model.heights[line].clone_from(heights);
            lines[&line].rebuild();
        }
        Step::Scroll { to } => {
            model.scroll = to;
            pane.as_ref().expect("pane painted").repaint();
        }
    }
}

fn press(ui: &mut TypedUi<Lines>, live: &Shared, position: Point) -> Vec<(usize, usize)> {
    let (button, modifiers) = (PointerButton::Primary, Modifiers::NONE);
    ui.handle_event(Event::PointerPressed {
        position,
        button,
        modifiers,
    });
    ui.handle_event(Event::PointerReleased {
        position,
        button,
        modifiers,
    });
    std::mem::take(&mut live.borrow_mut().hits)
}

fn shown(dump: &str) -> String {
    let mut shown = String::new();
    let mut culled_at = None;
    for line in dump.lines() {
        let depth = line.len() - line.trim_start().len();
        if culled_at.is_some_and(|culled| depth > culled) {
            continue;
        }
        culled_at = line.ends_with(" culled").then_some(depth);
        shown.push_str(line);
        shown.push('\n');
    }
    shown
}

#[test]
fn incremental_frames_match_a_fresh_ui() {
    Property::new().cases(32).check(session, |session| {
        let mut now = Instant::now();
        let (mut ui, live, mut scene) = open_lines(&session.model, now);
        for (at, (step, probe)) in session.steps.iter().enumerate() {
            take(&live, step);
            now += Duration::from_millis(16);
            ui.render(Rendering::new(&mut scene).with_time(now));
            let model = live.borrow().model().clone();
            let (mut fresh, fresh_live, _) = open_lines(&model, now);
            assert_eq!(
                shown(&ui.dump()),
                shown(&fresh.dump()),
                "step {at} ({step:?}) left the incremental frame unlike a fresh one"
            );
            assert_eq!(
                press(&mut ui, &live, *probe),
                press(&mut fresh, &fresh_live, *probe),
                "step {at} ({step:?}) hit unlike a fresh frame at {probe:?}"
            );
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
