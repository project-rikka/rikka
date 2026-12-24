use std::sync::Arc;
use std::time::Instant;

use rikka_renderer::Scene;
use rikka_sync::Mutex;
use rikka_test_property::{Property, Source};
use rikka_theme::Theme;
use rikka_types::{Modifiers, Point, PointerButton, Rect, RoundedRect, Size};
use rikka_ui::{
    Element, Event, EventCtx, Layout, Length, PaintCtx, Rendering, State, Styled, TypedUi, View,
    Widget,
};

const VIEW: Size = Size::new(400.0, 300.0);

const PANEL: u32 = u32::MAX;

const FAR: f32 = -10_000.0;

type Hits = Arc<Mutex<Vec<u32>>>;

#[derive(Clone, Debug)]
struct Spec {
    width: u16,
    height: u16,
    offset: Option<(i16, i16)>,
    clipped: bool,
    children: Vec<Spec>,
}

#[derive(Debug)]
struct Scenario {
    wrap: bool,
    gap: u8,
    cells: Vec<Spec>,
    points: Vec<Point>,
}

fn nested(source: &mut Source, within: u16) -> Spec {
    let overflows = source.chance(0.05);
    Spec {
        width: source.int(0..=80),
        height: match overflows {
            true => source.int(0..=40),
            false => source.int(0..=within),
        },
        offset: source
            .chance(0.05)
            .then(|| (source.int(-30..=30), source.int(-30..=30))),
        clipped: source.chance(0.2),
        children: Vec::new(),
    }
}

fn spec(source: &mut Source, line: Option<u16>) -> Spec {
    let irregular = source.chance(0.01);
    let height = line.unwrap_or_else(|| source.int(0..=24));
    Spec {
        width: source.int(0..=48),
        height,
        offset: irregular.then(|| (source.int(-30..=30), source.int(-30..=30))),
        clipped: source.chance(0.2),
        children: match source.chance(0.1) {
            true => source.vec(1..=3, |source| nested(source, height)),
            false => Vec::new(),
        },
    }
}

fn point(source: &mut Source) -> Point {
    let mut along =
        |most: f32| f32::from(source.int(-4..=most as i16 + 4)) + source.pick(&[0.0, 0.5]);
    Point::new(along(VIEW.width), along(VIEW.height))
}

fn scenario(source: &mut Source) -> Scenario {
    let wrap = source.bool();
    let line = wrap.then(|| source.int(0..=24));
    Scenario {
        wrap,
        gap: source.int(0..=6),
        cells: source.vec(64..=160, |source| spec(source, line)),
        points: source.vec(24..=24, point),
    }
}

struct Panel {
    wrap: bool,
    gap: f32,
    hits: Hits,
}

impl Widget for Panel {
    type State = ();

    fn layout(&self) -> Layout {
        let layout = match self.wrap {
            true => Layout {
                wrap: true,
                ..Layout::row()
            },
            false => Layout::column(),
        };
        layout
            .gap_exact(self.gap, self.gap)
            .size(Length::px(VIEW.width), Length::px(VIEW.height))
    }

    fn paint(&self, (): &mut (), _ctx: &mut PaintCtx<'_>) {}

    fn event(&self, (): &mut (), event: &Event, _ctx: &mut EventCtx<'_>) {
        if let Event::PointerPressed { .. } = event {
            self.hits.lock().push(PANEL);
        }
    }
}

struct Cell {
    index: u32,
    size: Size,
    hits: Hits,
}

impl Widget for Cell {
    type State = ();

    fn layout(&self) -> Layout {
        Layout::row()
            .size(Length::px(self.size.width), Length::px(self.size.height))
            .shrink(0.0)
    }

    fn paint(&self, (): &mut (), _ctx: &mut PaintCtx<'_>) {}

    fn event(&self, (): &mut (), event: &Event, _ctx: &mut EventCtx<'_>) {
        if let Event::PointerPressed { .. } = event {
            self.hits.lock().push(self.index);
        }
    }
}

fn cell(spec: &Spec, next: &mut u32, hits: &Hits) -> Element {
    let index = *next;
    *next += 1;
    let children = spec
        .children
        .iter()
        .map(|child| cell(child, next, hits))
        .collect();
    let mut element = Element::with_children(
        Cell {
            index,
            size: Size::new(f32::from(spec.width), f32::from(spec.height)),
            hits: Arc::clone(hits),
        },
        children,
    );
    if spec.clipped {
        element = element.clipped();
    }
    if let Some((x, y)) = spec.offset {
        element = element.offset(f32::from(x), f32::from(y));
    }
    element
}

#[derive(State)]
struct Shown {
    scenario: Arc<Scenario>,
    unordered: bool,
    hits: Hits,
}

fn shown(shown: &Shown) -> Element {
    let mut next = 0;
    let mut cells: Vec<Element> = shown
        .scenario
        .cells
        .iter()
        .map(|spec| cell(spec, &mut next, &shown.hits))
        .collect();
    if shown.unordered {
        let stray = Cell {
            index: next,
            size: Size::ZERO,
            hits: Arc::clone(&shown.hits),
        };
        cells.push(Element::new(stray).position(FAR, FAR));
    }
    Element::with_children(
        Panel {
            wrap: shown.scenario.wrap,
            gap: f32::from(shown.scenario.gap),
            hits: Arc::clone(&shown.hits),
        },
        cells,
    )
}

fn hit_paths(scenario: &Arc<Scenario>, unordered: bool) -> Vec<Vec<u32>> {
    let hits = Hits::default();
    let mut ui = TypedUi::new(
        Shown {
            scenario: Arc::clone(scenario),
            unordered,
            hits: Arc::clone(&hits),
        },
        shown,
        Theme::dark(),
    );
    ui.set_viewport(VIEW, 1.0);
    ui.render(Rendering::new(&mut Scene::new()).with_time(Instant::now()));
    scenario
        .points
        .iter()
        .map(|&position| {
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
            std::mem::take(&mut *hits.lock())
        })
        .collect()
}

#[test]
fn wide_containers_hit_the_same_path_as_a_linear_scan() {
    Property::new().check(scenario, |scenario| {
        let scenario = Arc::new(scenario);
        assert_eq!(hit_paths(&scenario, false), hit_paths(&scenario, true));
    });
}

struct Zoomer;

impl Widget for Zoomer {
    type State = ();

    fn layout(&self) -> Layout {
        Layout::row().size(Length::px(VIEW.width), Length::px(VIEW.height))
    }

    fn paint(&self, (): &mut (), ctx: &mut PaintCtx<'_>) {
        let bounds = ctx.bounds();
        let left = Size::new(bounds.width() / 2.0, bounds.height());
        ctx.set_subtree_scale(2.0, bounds.origin);
        ctx.set_children_clip(RoundedRect::rect(Rect::from_origin_size(
            bounds.origin,
            left,
        )));
    }
}

#[derive(State)]
struct Zoomed {
    hits: Hits,
}

fn zoomed(zoomed: &Zoomed) -> Element {
    let content = Cell {
        index: 0,
        size: VIEW,
        hits: Arc::clone(&zoomed.hits),
    };
    Element::with_children(Zoomer, vec![Element::new(content)])
}

#[test]
fn a_children_clip_stays_in_place_under_a_subtree_scale() {
    let hits = Hits::default();
    let mut ui = TypedUi::new(
        Zoomed {
            hits: Arc::clone(&hits),
        },
        zoomed,
        Theme::dark(),
    );
    ui.set_viewport(VIEW, 1.0);
    ui.render(Rendering::new(&mut Scene::new()).with_time(Instant::now()));
    let mut reaches_content = |position: Point| {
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
        std::mem::take(&mut *hits.lock()).contains(&0)
    };
    assert!(reaches_content(Point::new(VIEW.width / 4.0, 20.0)));
    assert!(!reaches_content(Point::new(VIEW.width * 3.0 / 4.0, 20.0)));
}
