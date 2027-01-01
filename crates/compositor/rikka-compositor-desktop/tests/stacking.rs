use std::collections::HashSet;

use crate::common::{World, drawn_hit, rect, under};
use rikka_compositor_desktop::{
    Drawn, Error, Frame, Placement, SceneLayers, SnapshotId, Stack, Target, Visibility, WindowId,
    Workspace,
};
use rikka_compositor_geometry::{Logical, Rect};
use rikka_compositor_shell::PopupParent;
use rikka_compositor_types::OutputId;
use rikka_test_property::{Source, StateMachine, check_machine};

const WORKSPACES: usize = 2;
const SCREENS: [(i32, i32, i32, i32); 2] = [(0, 0, 800, 600), (800, 0, 800, 600)];

#[derive(Debug)]
enum Operation {
    Add {
        geometry: Rect<i32, Logical>,
        unmanaged: bool,
        workspace: Option<(usize, usize)>,
    },
    Popup {
        window: WindowId,
        geometry: Rect<i32, Logical>,
    },
    Remove(WindowId),
    Restack(WindowId, Stack),
    Minimize(WindowId),
    Unminimize(WindowId),
    Exit(WindowId),
    Show {
        screen: usize,
        number: usize,
    },
    Probe {
        x: f64,
        y: f64,
        around: SceneLayers,
    },
}

struct Stacking {
    world: World,
    outputs: Vec<OutputId>,
    managed: Vec<WindowId>,
    unmanaged: Vec<WindowId>,
    minimized: HashSet<WindowId>,
    exiting: HashSet<WindowId>,
    gone: Vec<WindowId>,
    snapshots: u64,
}

impl Stacking {
    fn new() -> Stacking {
        let mut world = World::new(WORKSPACES);
        let outputs = SCREENS
            .iter()
            .map(|&(x, y, w, h)| world.output(rect(x, y, w, h)))
            .collect();
        Stacking {
            world,
            outputs,
            managed: Vec::new(),
            unmanaged: Vec::new(),
            minimized: HashSet::new(),
            exiting: HashSet::new(),
            gone: Vec::new(),
            snapshots: 0,
        }
    }

    fn live(&self) -> Vec<WindowId> {
        self.managed
            .iter()
            .chain(&self.unmanaged)
            .copied()
            .collect()
    }

    fn known(&self, id: WindowId) -> Result<(), Error> {
        match self.live().contains(&id) {
            true => Ok(()),
            false => Err(Error::UnknownWindow(id)),
        }
    }

    fn order_of(&mut self, id: WindowId) -> &mut Vec<WindowId> {
        match self.unmanaged.contains(&id) {
            true => &mut self.unmanaged,
            false => &mut self.managed,
        }
    }

    fn restacked(&self, id: WindowId, to: Stack) -> Result<Vec<WindowId>, Error> {
        self.known(id)?;
        if self.exiting.contains(&id) {
            return Err(Error::Exiting(id));
        }
        let unmanaged = self.unmanaged.contains(&id);
        let mut order = match unmanaged {
            true => self.unmanaged.clone(),
            false => self.managed.clone(),
        };
        if let Stack::Above(other) | Stack::Below(other) = to {
            self.known(other)?;
            if self.unmanaged.contains(&other) != unmanaged {
                return Err(Error::SeparateStacks { window: id, other });
            }
            if other == id {
                return Ok(order);
            }
        }
        let from = order
            .iter()
            .position(|stacked| *stacked == id)
            .expect("stacked");
        let live_above = order[from + 1..]
            .iter()
            .any(|stacked| !self.exiting.contains(stacked));
        if to == Stack::Top && !live_above {
            return Ok(order);
        }
        order.remove(from);
        let at = match to {
            Stack::Top => {
                order
                    .iter()
                    .rposition(|stacked| !self.exiting.contains(stacked))
                    .expect("a live window above")
                    + 1
            }
            Stack::Bottom => 0,
            Stack::Above(other) => order.iter().position(|s| *s == other).expect("stacked") + 1,
            Stack::Below(other) => order.iter().position(|s| *s == other).expect("stacked"),
        };
        order.insert(at, id);
        Ok(order)
    }

    fn restack(&mut self, id: WindowId, to: Stack) -> Result<bool, Error> {
        let order = self.restacked(id, to)?;
        let stack = self.order_of(id);
        let changed = *stack != order;
        *stack = order;
        Ok(changed)
    }

    fn forget(&mut self, id: WindowId) {
        self.managed.retain(|stacked| *stacked != id);
        self.unmanaged.retain(|stacked| *stacked != id);
        self.minimized.remove(&id);
        self.exiting.remove(&id);
        self.gone.push(id);
    }

    fn window(&self, source: &mut Source) -> Option<WindowId> {
        let live = self.live();
        match (live.is_empty(), self.gone.is_empty()) {
            (true, true) => None,
            (false, _) if self.gone.is_empty() || source.below(8) > 0 => Some(source.pick(&live)),
            _ => Some(source.pick(&self.gone)),
        }
    }

    fn check_ids(&self) {
        let desktop = &self.world.desktop;
        let live = self.live();
        assert_eq!(
            desktop.stacking().collect::<Vec<_>>(),
            live,
            "stacking order"
        );
        assert_eq!(desktop.windows().count(), live.len(), "live windows");
        for id in &live {
            let window = desktop.window(*id).expect("a live window resolves");
            let visibility = window.visibility();
            assert_eq!(
                visibility == Visibility::Minimized,
                self.minimized.contains(id)
            );
            assert_eq!(
                matches!(visibility, Visibility::Exiting(_)),
                self.exiting.contains(id)
            );
        }
        for id in &self.gone {
            assert!(
                desktop.window(*id).is_none(),
                "{id:?} resolves after removal"
            );
        }
    }
}

fn geometry(source: &mut Source) -> Rect<i32, Logical> {
    rect(
        source.int(-100..=1500),
        source.int(-100..=600),
        source.int(20..=600),
        source.int(20..=500),
    )
}

impl StateMachine for Stacking {
    type Operation = Operation;

    fn operation(&self, source: &mut Source) -> Operation {
        let Some(id) = self.window(source).filter(|_| source.below(6) > 0) else {
            return Operation::Add {
                geometry: geometry(source),
                unmanaged: source.chance(0.2),
                workspace: source
                    .bool()
                    .then(|| (source.below(SCREENS.len()), source.int(1..=WORKSPACES))),
            };
        };
        let live = self.live();
        match source.below(9) {
            0 if !self.exiting.contains(&id) && live.contains(&id) => Operation::Popup {
                window: id,
                geometry: rect(
                    source.int(-50..=300),
                    source.int(-50..=300),
                    source.int(10..=200),
                    source.int(10..=200),
                ),
            },
            1 => Operation::Remove(id),
            2 => Operation::Minimize(id),
            3 => Operation::Unminimize(id),
            4 => Operation::Exit(id),
            5 => Operation::Show {
                screen: source.below(SCREENS.len()),
                number: source.int(1..=WORKSPACES),
            },
            6 => Operation::Probe {
                x: f64::from(source.int(0..1600)) + 0.5,
                y: f64::from(source.int(0..600)) + 0.5,
                around: source.pick(&[SceneLayers::ALL, SceneLayers::WITHOUT_WINDOWS]),
            },
            _ => {
                let other = self.window(source).unwrap_or(id);
                let to = source.pick(&[
                    Stack::Top,
                    Stack::Bottom,
                    Stack::Above(other),
                    Stack::Below(other),
                ]);
                Operation::Restack(id, to)
            }
        }
    }

    fn apply(&mut self, operation: &Operation) {
        match *operation {
            Operation::Add {
                geometry,
                unmanaged,
                workspace,
            } => {
                let mut new = self.world.new_window(geometry);
                if let Some((screen, number)) = workspace {
                    new = new.with_workspace(Workspace::new(self.outputs[screen], number));
                }
                if unmanaged {
                    new = new.unmanaged();
                }
                let id = self.world.desktop.add_window(new).expect("a new window");
                assert!(!self.gone.contains(&id), "{id:?} reused a removed id");
                match unmanaged {
                    true => self.unmanaged.push(id),
                    false => self.managed.push(id),
                }
            }
            Operation::Popup { window, geometry } => {
                let toplevel = self.world.toplevel_of(window);
                self.world.popup(PopupParent::Toplevel(toplevel), geometry);
            }
            Operation::Remove(id) => {
                let live = self.known(id).is_ok();
                assert_eq!(self.world.desktop.remove_window(id).is_some(), live);
                if live {
                    self.forget(id);
                }
            }
            Operation::Restack(id, to) => {
                let expected = self.restack(id, to);
                assert_eq!(self.world.desktop.restack(id, to), expected, "first {to:?}");
                if expected.is_ok() {
                    assert_eq!(
                        self.world.desktop.restack(id, to),
                        Ok(false),
                        "repeated {to:?}"
                    );
                }
            }
            Operation::Minimize(id) => {
                let expected = self.known(id).and_then(|()| {
                    if self.unmanaged.contains(&id) {
                        return Err(Error::Unmanaged(id));
                    }
                    if self.exiting.contains(&id) {
                        return Err(Error::Exiting(id));
                    }
                    Ok(self.minimized.insert(id))
                });
                assert_eq!(self.world.desktop.minimize(id), expected);
            }
            Operation::Unminimize(id) => {
                let expected = self.known(id).map(|()| self.minimized.remove(&id));
                if expected == Ok(true) {
                    self.restack(id, Stack::Top).expect("raised");
                }
                assert_eq!(self.world.desktop.unminimize(id), expected);
            }
            Operation::Exit(id) => {
                let shown = self
                    .world
                    .desktop
                    .window(id)
                    .map(|window| window.visibility() == Visibility::Shown);
                self.snapshots += 1;
                let result = self
                    .world
                    .desktop
                    .exit_window(id, SnapshotId::new(self.snapshots));
                match shown {
                    None => assert_eq!(result, Err(Error::UnknownWindow(id))),
                    Some(shown) => {
                        assert_eq!(result, Ok(shown));
                        match shown {
                            true => {
                                self.exiting.insert(id);
                            }
                            false => self.forget(id),
                        }
                    }
                }
            }
            Operation::Show { screen, number } => {
                let workspace = Workspace::new(self.outputs[screen], number);
                self.world
                    .desktop
                    .show_workspace(workspace)
                    .expect("a workspace");
            }
            Operation::Probe { x, y, around } => {
                assert_eq!(
                    under(&self.world, x, y, around),
                    drawn_hit(&self.world, x, y, around),
                    "hit at {x},{y}"
                );
            }
        }
        self.check_ids();
    }
}

#[test]
fn stacking_follows_an_ordered_model_and_hits_follow_drawing() {
    check_machine(Stacking::new);
}

fn drawn_windows(world: &World, output: rikka_compositor_types::OutputId) -> Vec<Drawn> {
    world.drawn(output, SceneLayers::ALL)
}

#[test]
fn minimized_window_is_hidden() {
    let mut world = World::new(10);
    let output = world.output(rect(0, 0, 1920, 1080));
    let window = world.window(rect(100, 100, 400, 300));
    let toplevel = world.toplevel_of(window);

    assert_eq!(world.desktop.minimize(window), Ok(true));
    assert_eq!(world.desktop.minimize(window), Ok(false));
    assert_eq!(world.desktop.window_for_toplevel(toplevel), Some(window));
    assert!(drawn_windows(&world, output).is_empty());
    assert_eq!(
        world
            .desktop
            .element_under(&world.trees, crate::common::point(200.0, 200.0), |_| {
                SceneLayers::ALL
            }),
        None
    );
}

#[test]
fn fullscreen_window_owns_output_until_a_large_one_covers_it() {
    let mut world = World::new(10);
    let output = world.output(rect(0, 0, 1920, 1080));
    let player = world.window(rect(0, 0, 1920, 1079));
    assert_eq!(world.desktop.fullscreen_on(output), None);
    place(&mut world, player, Placement::Fullscreen);
    assert_eq!(world.desktop.fullscreen_on(output), Some(player));

    let other = world.window(rect(0, 30, 1920, 1050));
    for (placement, owner) in [
        (Placement::Floating, Some(player)),
        (Placement::Tiled, None),
        (Placement::Maximized, None),
    ] {
        place(&mut world, other, placement);
        assert_eq!(
            world.desktop.fullscreen_on(output),
            owner,
            "{placement:?} window over a fullscreen one"
        );
    }
    world.desktop.minimize(other).expect("minimized");
    assert_eq!(world.desktop.fullscreen_on(output), Some(player));
}

#[test]
fn undecorated_window_as_large_as_the_output_owns_it() {
    let mut world = World::new(10);
    let output = world.output(rect(0, 0, 1920, 1080));
    let game = world.window(rect(0, 0, 1920, 1080));
    assert_eq!(world.desktop.fullscreen_on(output), Some(game));

    world
        .desktop
        .window_mut(game)
        .expect("the window")
        .set_frame(Frame {
            title: 30,
            reach: 0,
        });
    assert_eq!(world.desktop.fullscreen_on(output), None);
}

#[test]
fn nothing_shows_beside_a_fullscreen_window_that_leaves_bars() {
    let mut world = World::new(10);
    let output = world.output(rect(0, 0, 1280, 720));
    let under_it = world.window(rect(20, 20, 400, 300));
    let game = world.window(rect(160, 0, 960, 720));
    place(&mut world, game, Placement::Fullscreen);
    let dialog = world.window(rect(300, 200, 200, 100));
    let bare = SceneLayers {
        top: false,
        windows: true,
        backdrop: false,
    };
    let cases = [
        (
            SceneLayers::ALL,
            vec![under_it, game, dialog],
            Some(under_it),
        ),
        (bare, vec![game, dialog], None),
    ];
    for (around, shown, in_the_bar) in cases {
        let drawn: Vec<_> = world
            .drawn(output, around)
            .iter()
            .filter_map(|drawn| match drawn {
                Drawn::Surface {
                    target: Target::Window(id),
                    ..
                } => Some(*id),
                _ => None,
            })
            .collect();
        assert_eq!(drawn, shown, "{around:?}");
        let hit =
            world
                .desktop
                .element_under(&world.trees, crate::common::point(40.0, 40.0), |_| around);
        let hit = hit.map(|under| under.target);
        assert_eq!(hit, in_the_bar.map(Target::Window), "{around:?}");
    }
}

#[test]
fn fullscreen_window_scrolled_away_leaves_output() {
    let mut world = World::new(10);
    let output = world.output(rect(0, 0, 1920, 1080));
    let player = world.window(rect(-960, 0, 1920, 1080));
    place(&mut world, player, Placement::Fullscreen);
    assert_eq!(world.desktop.fullscreen_on(output), None);
}

fn place(world: &mut World, window: WindowId, placement: Placement) {
    world
        .desktop
        .window_mut(window)
        .expect("the window")
        .set_placement(placement);
}
