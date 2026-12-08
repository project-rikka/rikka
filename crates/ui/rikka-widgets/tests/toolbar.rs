use std::cmp::Reverse;

use rikka_renderer::Scene;
use rikka_test_property::{Property, Source};
use rikka_theme::Theme;
use rikka_types::{Key, KeyCode, KeyLocation, Modifiers, Point, PointerButton, Size};
use rikka_ui::*;
use rikka_widgets::*;

const HEIGHT: f32 = 300.0;
const ROW: f32 = 19.0;
const SLOT: f32 = 38.0;
const FIRST: f32 = 23.0;

#[derive(State, Default)]
struct Bench {
    pressed: Vec<&'static str>,
    volume: f32,
}

fn tool(name: &'static str) -> ToolButton {
    tool_button(MaterialSymbol::STAR, name)
        .on_press(move |bench: &mut Bench| bench.pressed.push(name))
}

fn bench(bench: &Bench) -> impl View {
    column_of([toolbar()
        .group(tool_group([tool("pinned")]).priority(ToolPriority::Pinned))
        .group(tool_group([tool("high")]).priority(ToolPriority::High))
        .group(tool_group([tool("low")]).priority(ToolPriority::Low))
        .group(
            tool_group([tool_item(spacer().width(30.0)).overflow([menu_slider(
                "volume",
                bench.volume,
                0.0..=1.0,
            )
            .step(0.25)
            .on_change(|bench: &mut Bench, volume: f32| bench.volume = volume)])])
            .priority(ToolPriority::Normal),
        )])
    .fill()
}

fn shown(width: f32) -> (TypedUi<Bench>, Scene) {
    let mut scene = Scene::new();
    let mut ui = TypedUi::new(Bench::default(), bench, Theme::dark());
    ui.set_viewport(Size::new(width, HEIGHT), 1.0);
    ui.render(&mut scene);
    ui.render(&mut scene);
    (ui, scene)
}

fn click<S: State>(ui: &mut TypedUi<S>, scene: &mut Scene, slot: usize) {
    tap(ui, scene, Point::new(FIRST + SLOT * slot as f32, ROW));
}

fn press<S: State>(ui: &mut TypedUi<S>, scene: &mut Scene, key: Key) {
    ui.handle_event(Event::KeyPressed {
        key,
        code: KeyCode::UNKNOWN,
        location: KeyLocation::Standard,
        modifiers: Modifiers::NONE,
    });
    ui.render(scene);
}

#[test]
fn collapsed_group_is_chosen_from_the_overflow_menu() {
    let (mut ui, mut scene) = shown(150.0);
    click(&mut ui, &mut scene, 2);
    press(&mut ui, &mut scene, Key::ArrowDown);
    press(&mut ui, &mut scene, Key::Enter);
    assert_eq!(ui.state().pressed, ["low"]);
}

#[derive(State, Default)]
struct Compacting {
    pressed: Vec<&'static str>,
}

fn target(name: &'static str, width: f32) -> impl View {
    container(spacer().width(width).height(BAR))
        .focusless()
        .on_press(move |compacting: &mut Compacting| compacting.pressed.push(name))
}

fn compacting(_: &Compacting) -> impl View {
    column_of([toolbar()
        .gap(0.0)
        .padding(Inset::NONE)
        .group(
            tool_group([tool_item(target("full", 100.0)).compact(target("compact", 30.0))])
                .priority(ToolPriority::Pinned),
        )
        .group(tool_group([tool_item(target("low", 50.0))]).priority(ToolPriority::Low))])
    .fill()
}

struct Reach {
    x: f32,
    target: Option<&'static str>,
}

const fn reach(x: f32, target: Option<&'static str>) -> Reach {
    Reach { x, target }
}

#[test]
fn groups_compact_before_they_collapse() {
    let cases = [
        (
            160.0,
            [reach(50.0, Some("full")), reach(125.0, Some("low"))],
        ),
        (
            120.0,
            [reach(15.0, Some("compact")), reach(55.0, Some("low"))],
        ),
        (
            80.0,
            [reach(15.0, Some("compact")), reach(55.0, Some("low"))],
        ),
        (40.0, [reach(15.0, Some("compact")), reach(35.0, None)]),
    ];
    for (room, taps) in cases {
        let mut scene = Scene::new();
        let mut ui = TypedUi::new(Compacting::default(), compacting, Theme::dark());
        ui.set_viewport(Size::new(room, HEIGHT), 1.0);
        ui.render(&mut scene);
        ui.render(&mut scene);
        for tapped in &taps {
            tap(&mut ui, &mut scene, Point::new(tapped.x, BAR / 2.0));
        }
        let expected: Vec<&str> = taps.iter().filter_map(|tapped| tapped.target).collect();
        assert_eq!(ui.state().pressed, expected, "taps at {room} px");
    }
}

const PRIORITIES: [ToolPriority; 4] = [
    ToolPriority::Low,
    ToolPriority::Normal,
    ToolPriority::High,
    ToolPriority::Pinned,
];
const BAR: f32 = 24.0;

#[derive(State, Default)]
struct Fit {
    widths: Vec<f32>,
    priorities: Vec<ToolPriority>,
    pressed: Vec<usize>,
}

fn fitted(fit: &Fit) -> impl View {
    let mut bar = toolbar().gap(0.0).padding(Inset::NONE);
    for (index, (&width, &priority)) in fit.widths.iter().zip(&fit.priorities).enumerate() {
        let target = container(spacer().width(width).height(BAR))
            .focusless()
            .on_press(move |fit: &mut Fit| fit.pressed.push(index));
        bar = bar.group(tool_group([tool_item(target)]).priority(priority));
    }
    column_of([bar]).fill()
}

#[derive(Debug)]
enum Change {
    Priority { group: usize, to: ToolPriority },
    Room(f32),
}

#[derive(Debug)]
struct Refits {
    widths: Vec<f32>,
    priorities: Vec<ToolPriority>,
    room: f32,
    changes: Vec<Change>,
}

fn room(source: &mut Source) -> f32 {
    f32::from(source.int(0..=600u16))
}

fn refits(source: &mut Source) -> Refits {
    let groups = source.int(1..=6usize);
    Refits {
        widths: (0..groups)
            .map(|_| f32::from(source.int(8..=160u16)))
            .collect(),
        priorities: (0..groups).map(|_| source.pick(&PRIORITIES)).collect(),
        room: room(source),
        changes: source.vec(0..=6, |source| match source.below(3) {
            0 => Change::Room(room(source)),
            _ => Change::Priority {
                group: source.below(groups),
                to: source.pick(&PRIORITIES),
            },
        }),
    }
}

fn greedy_shown(widths: &[f32], priorities: &[ToolPriority], room: f32) -> Vec<bool> {
    let mut shown = vec![true; widths.len()];
    let mut collapsing: Vec<usize> = (0..widths.len())
        .filter(|&group| priorities[group] != ToolPriority::Pinned)
        .collect();
    collapsing.sort_by_key(|&group| (priorities[group], Reverse(group)));
    for group in collapsing {
        let needed: f32 = (0..widths.len())
            .filter(|&group| shown[group])
            .map(|group| widths[group])
            .sum();
        if needed <= room {
            break;
        }
        shown[group] = false;
    }
    shown
}

fn assert_greedy(ui: &mut TypedUi<Fit>, scene: &mut Scene, room: f32) {
    let (widths, priorities) = (ui.state().widths.clone(), ui.state().priorities.clone());
    let shown = greedy_shown(&widths, &priorities, room);
    ui.update(|fit| fit.pressed.clear());
    let mut expected = Vec::new();
    let mut x = 0.0;
    for group in (0..widths.len()).filter(|&group| shown[group]) {
        let centre = x + widths[group] / 2.0;
        if centre < room - 1.0 {
            tap(ui, scene, Point::new(centre, BAR / 2.0));
            expected.push(group);
        }
        x += widths[group];
    }
    if x + 1.0 < room {
        tap(ui, scene, Point::new(x + 1.0, BAR / 2.0));
    }
    assert_eq!(
        ui.state().pressed,
        expected,
        "groups reached at {room} px with {priorities:?}"
    );
}

fn tap<S: State>(ui: &mut TypedUi<S>, scene: &mut Scene, at: Point) {
    ui.handle_event(Event::PointerMoved(at));
    ui.handle_event(Event::PointerPressed {
        position: at,
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
    });
    ui.handle_event(Event::PointerReleased {
        position: at,
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
    });
    ui.render(scene);
}

#[test]
fn collapsed_groups_depend_only_on_room_and_priorities() {
    Property::new().cases(48).check(refits, |refits| {
        let fit = Fit {
            widths: refits.widths,
            priorities: refits.priorities,
            pressed: Vec::new(),
        };
        let mut scene = Scene::new();
        let mut ui = TypedUi::new(fit, fitted, Theme::dark());
        let mut room = refits.room;
        ui.set_viewport(Size::new(room, HEIGHT), 1.0);
        ui.render(&mut scene);
        ui.render(&mut scene);
        assert_greedy(&mut ui, &mut scene, room);
        for change in refits.changes {
            match change {
                Change::Priority { group, to } => ui.update(|fit| fit.priorities[group] = to),
                Change::Room(to) => {
                    room = to;
                    ui.set_viewport(Size::new(room, HEIGHT), 1.0);
                }
            }
            ui.render(&mut scene);
            ui.render(&mut scene);
            assert_greedy(&mut ui, &mut scene, room);
        }
    });
}
