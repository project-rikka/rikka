use crate::common::{World, layer_state, point, rect, under};
use rikka_compositor_desktop::{Drawn, SceneLayers, SurfaceTrees, Target};
use rikka_compositor_protocols::zwlr_layer_shell_v1::Layer as Level;
use rikka_compositor_protocols::zwlr_layer_surface_v1::Anchor;
use rikka_compositor_shell::PopupParent;

fn drawn_hit(world: &World, x: f64, y: f64, around: SceneLayers) -> Option<Target> {
    let at = point(x, y);
    let output = world.desktop.output_at(at)?;
    world
        .drawn(output, around)
        .into_iter()
        .rev()
        .find_map(|drawn| {
            let Drawn::Surface {
                target,
                root,
                location,
            } = drawn
            else {
                return None;
            };
            world
                .trees
                .surface_under(root, at - location.to_f64())
                .map(|_| target)
        })
}

#[test]
fn hit_test_follows_draw_order() {
    let mut world = World::new(10);
    let left = world.output(rect(0, 0, 800, 600));
    let right = world.output(rect(800, 0, 800, 600));
    for (level, anchor) in [
        (Level::Background, Anchor::all()),
        (Level::Bottom, Anchor::BOTTOM),
        (Level::Top, Anchor::TOP),
        (Level::Overlay, Anchor::RIGHT),
    ] {
        for output in [left, right] {
            let layer = world.layer(output, layer_state(level, anchor, 0, 300, 200));
            world.arrange(output);
            let menu = world.popup(PopupParent::Layer(layer), rect(40, 30, 120, 90));
            world.popup(PopupParent::Popup(menu), rect(60, 50, 90, 70));
        }
    }
    let lower = world.window(rect(50, 50, 400, 300));
    let upper = world.window(rect(600, 100, 400, 300));
    let lower_menu = world.popup(
        PopupParent::Toplevel(world.toplevel_of(lower)),
        rect(300, 200, 200, 150),
    );
    world.popup(PopupParent::Popup(lower_menu), rect(150, 100, 100, 100));
    world.popup(PopupParent::Popup(lower_menu), rect(-50, -20, 100, 100));
    world.popup(
        PopupParent::Toplevel(world.toplevel_of(upper)),
        rect(100, 250, 150, 150),
    );
    world.unmanaged_window(rect(700, 250, 200, 80));
    let minimized = world.window(rect(0, 0, 800, 600));
    world.desktop.minimize(minimized).expect("minimized");

    let everything = [
        SceneLayers::ALL,
        SceneLayers::WITHOUT_WINDOWS,
        SceneLayers {
            top: false,
            windows: true,
            backdrop: false,
        },
    ];
    for around in everything {
        for y in (0..600).step_by(7) {
            for x in (0..1600).step_by(11) {
                let (x, y) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
                assert_eq!(
                    under(&world, x, y, around),
                    drawn_hit(&world, x, y, around),
                    "at {x},{y} with {around:?}"
                );
            }
        }
    }
}

#[test]
fn deep_popup_chain_draws_iteratively() {
    let mut world = World::new(10);
    let output = world.output(rect(0, 0, 1920, 1080));
    let window = world.window(rect(0, 0, 400, 400));
    let mut parent = PopupParent::Toplevel(world.toplevel_of(window));
    let mut deepest = None;
    for _ in 0..20_000 {
        let popup = world.popup(parent, rect(0, 0, 10, 10));
        parent = PopupParent::Popup(popup);
        deepest = Some(popup);
    }
    let deepest = deepest.expect("a popup");
    assert_eq!(world.drawn(output, SceneLayers::ALL).len(), 20_001);
    assert_eq!(
        under(&world, 5.0, 5.0, SceneLayers::ALL),
        Some(Target::Popup(deepest))
    );
}
