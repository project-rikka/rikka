use crate::common::{World, rect};
use rikka_compositor_desktop::{Visibility, Workspace};

#[test]
fn switching_workspace_swaps_visible_windows() {
    let mut world = World::new(10);
    let output = world.output(rect(0, 0, 1920, 1080));
    let first = world.window(rect(10, 10, 100, 100));
    let waiting = world.window_on(rect(10, 10, 100, 100), Workspace::new(output, 2));
    assert_eq!(
        world
            .desktop
            .window(waiting)
            .map(|window| window.visibility()),
        Some(Visibility::OnHiddenWorkspace)
    );

    let switch = world
        .desktop
        .show_workspace(Workspace::new(output, 2))
        .expect("a known workspace")
        .expect("a switch");
    assert_eq!(switch.from, Workspace::new(output, 1));
    assert_eq!(switch.leaving, [first]);
    assert_eq!(switch.arriving, [waiting]);
    assert_eq!(
        world
            .desktop
            .window(first)
            .map(|window| window.visibility()),
        Some(Visibility::OnHiddenWorkspace)
    );
    assert_eq!(
        world
            .desktop
            .window(waiting)
            .map(|window| window.visibility()),
        Some(Visibility::Shown)
    );
    assert!(
        world
            .desktop
            .window_for_toplevel(world.toplevel_of(first))
            .is_some()
    );

    assert_eq!(
        world.desktop.show_workspace(Workspace::new(output, 2)),
        Ok(None)
    );
}

#[test]
fn removed_output_moves_windows_to_same_workspace() {
    let mut world = World::new(10);
    let staying = world.output(rect(0, 0, 1000, 800));
    let going = world.output(rect(1000, 0, 1000, 800));
    let shown = world.window(rect(1100, 100, 200, 200));
    let parked = world.window_on(rect(1100, 100, 200, 200), Workspace::new(going, 7));
    let untouched = world.window(rect(100, 100, 200, 200));

    let removed = world.desktop.remove_output(going).expect("a known display");
    assert_eq!(removed.windows, [shown, parked]);
    let workspace_of = |id| {
        world
            .desktop
            .window(id)
            .and_then(|window| window.workspace())
    };
    assert_eq!(workspace_of(shown), Some(Workspace::new(staying, 1)));
    assert_eq!(workspace_of(parked), Some(Workspace::new(staying, 7)));
    assert_eq!(workspace_of(untouched), Some(Workspace::new(staying, 1)));
    assert_eq!(
        world
            .desktop
            .window(parked)
            .map(|window| window.visibility()),
        Some(Visibility::OnHiddenWorkspace)
    );
}

#[test]
fn window_moves_to_the_output_that_shows_most_of_it() {
    let cases = [
        ("wholly on its own", rect(100, 100, 200, 200), None),
        ("wholly on the other", rect(1100, 100, 200, 200), Some(3)),
        ("mostly on its own", rect(880, 100, 200, 200), None),
        ("mostly on the other", rect(920, 100, 200, 200), Some(3)),
        ("evenly on both", rect(900, 100, 200, 200), None),
        ("mostly below the other", rect(1100, 750, 200, 200), Some(3)),
        ("on neither", rect(1100, 900, 200, 200), None),
    ];
    for (place, area, moved) in cases {
        let mut world = World::new(10);
        let own = world.output(rect(0, 0, 1000, 800));
        let other = world.output(rect(1000, 0, 1000, 800));
        world
            .desktop
            .show_workspace(Workspace::new(other, 3))
            .expect("a known workspace");
        let window = world.window(rect(100, 100, 200, 200));
        let above = world.window(rect(100, 100, 200, 200));

        assert_eq!(
            world.desktop.rehome(window, area),
            Ok(moved.is_some()),
            "{place}"
        );
        let record = world.desktop.window(window).expect("a window");
        let expected = moved.map_or(Workspace::new(own, 1), |number| {
            Workspace::new(other, number)
        });
        assert_eq!(record.workspace(), Some(expected), "{place}");
        assert_eq!(record.visibility(), Visibility::Shown, "{place}");
        assert!(world.desktop.stacking().eq([window, above]), "{place}");
    }
}

#[test]
fn windows_out_of_sight_keep_their_workspace() {
    let mut world = World::new(10);
    let own = world.output(rect(0, 0, 1000, 800));
    world.output(rect(1000, 0, 1000, 800));
    let parked = world.window_on(rect(100, 100, 200, 200), Workspace::new(own, 2));
    let minimized = world.window(rect(100, 100, 200, 200));
    world.desktop.minimize(minimized).expect("a shown window");
    let unmanaged = world.unmanaged_window(rect(100, 100, 200, 200));

    for window in [parked, minimized, unmanaged] {
        let before = world.desktop.window(window).and_then(|it| it.workspace());
        let there = rect(1100, 100, 200, 200);
        assert_eq!(world.desktop.rehome(window, there), Ok(false));
        let after = world.desktop.window(window).and_then(|it| it.workspace());
        assert_eq!(after, before);
    }
}

#[test]
fn orphan_windows_move_to_next_output() {
    let mut world = World::new(10);
    let only = world.output(rect(0, 0, 1000, 800));
    let window = world.window_on(rect(10, 10, 100, 100), Workspace::new(only, 3));
    world.desktop.remove_output(only).expect("a known display");
    assert_eq!(
        world
            .desktop
            .window(window)
            .and_then(|window| window.workspace()),
        None
    );

    let next = world.output(rect(0, 0, 1280, 720));
    assert_eq!(
        world
            .desktop
            .window(window)
            .and_then(|window| window.workspace()),
        Some(Workspace::new(next, 1))
    );
    assert_eq!(
        world
            .desktop
            .window(window)
            .map(|window| window.visibility()),
        Some(Visibility::Shown)
    );
}
