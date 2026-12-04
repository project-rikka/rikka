use crate::common::{World, layer_state, rect};
use rikka_compositor_desktop::LayerConfigure;
use rikka_compositor_geometry::Size;
use rikka_compositor_protocols::zwlr_layer_shell_v1::Layer as Level;
use rikka_compositor_protocols::zwlr_layer_surface_v1::{Anchor, KeyboardInteractivity};
use rikka_compositor_shell::{LayerState, Margins};
use rikka_test_property::{Source, check};

fn across_top() -> Anchor {
    Anchor::TOP | Anchor::LEFT | Anchor::RIGHT
}

#[test]
fn exclusive_zone_shrinks_work_area() {
    let mut world = World::new(10);
    let output = world.output(rect(0, 0, 1920, 1080));
    let panel = world.layer(output, layer_state(Level::Top, across_top(), 40, 0, 40));

    let arrangement = world.arrange(output);
    assert_eq!(
        arrangement.configures,
        [LayerConfigure {
            layer: panel,
            size: Size::new(1920, 40)
        }]
    );
    assert!(arrangement.work_area_changed);
    assert!(arrangement.closed.is_empty());
    assert_eq!(
        world.desktop.layer(panel).map(|layer| layer.geometry()),
        Some(rect(0, 0, 1920, 40))
    );
    assert_eq!(
        world
            .desktop
            .output(output)
            .map(|output| output.work_area()),
        Some(rect(0, 40, 1920, 1040))
    );
}

#[test]
fn closes_surface_exceeding_margins() {
    let mut world = World::new(10);
    let output = world.output(rect(0, 0, 1920, 1080));
    let mut squeezed = layer_state(Level::Top, across_top(), 0, 0, 40);
    squeezed.margins = Margins {
        left: 1000,
        right: 1000,
        ..Margins::default()
    };
    let squeezed = world.layer(output, squeezed);

    let arrangement = world.arrange(output);
    assert_eq!(arrangement.closed, [squeezed]);
    assert!(arrangement.configures.is_empty());
    assert!(world.desktop.layer(squeezed).is_none());
}

#[test]
fn topmost_exclusive_layer_takes_keyboard() {
    let mut world = World::new(10);
    let output = world.output(rect(0, 0, 1920, 1080));
    let exclusive = |level| {
        let mut state = layer_state(level, Anchor::all(), 0, 0, 0);
        state.keyboard_interactivity = KeyboardInteractivity::Exclusive;
        state
    };
    let below = world.layer(output, exclusive(Level::Bottom));
    let launcher = world.layer(output, exclusive(Level::Top));
    let unmapped = world.layer(output, exclusive(Level::Overlay));
    for layer in [below, launcher] {
        world.desktop.set_layer_mapped(layer, true).expect("mapped");
    }
    assert_eq!(world.desktop.keyboard_layer(output), Some(launcher));

    world
        .desktop
        .set_layer_mapped(unmapped, true)
        .expect("mapped");
    assert_eq!(world.desktop.keyboard_layer(output), Some(unmapped));

    world.desktop.remove_layer(unmapped);
    world.desktop.remove_layer(launcher);
    assert_eq!(world.desktop.keyboard_layer(output), None);
}

fn edgy(source: &mut Source) -> i32 {
    match source.below(3) {
        0 => source.pick(&[i32::MIN, i32::MIN + 1, -1, 0, 1, i32::MAX - 1, i32::MAX]),
        _ => source.int(-2000..=4000),
    }
}

fn anchor(source: &mut Source) -> Anchor {
    [Anchor::TOP, Anchor::BOTTOM, Anchor::LEFT, Anchor::RIGHT]
        .into_iter()
        .filter(|_| source.bool())
        .fold(Anchor::empty(), |anchor, edge| anchor | edge)
}

fn layer(source: &mut Source) -> LayerState {
    let mut state = layer_state(
        source.pick(&[Level::Background, Level::Bottom, Level::Top, Level::Overlay]),
        anchor(source),
        edgy(source),
        edgy(source).saturating_abs(),
        edgy(source).saturating_abs(),
    );
    state.exclusive_edge = anchor(source);
    state.margins = Margins {
        top: edgy(source),
        right: edgy(source),
        bottom: edgy(source),
        left: edgy(source),
    };
    state
}

#[test]
fn any_layers_arrange_inside_the_output_once() {
    check(
        |source| source.vec(1..=5, layer),
        |states| {
            let mut world = World::new(10);
            let screen = rect(0, 0, 1920, 1080);
            let output = world.output(screen);
            let layers: Vec<_> = states
                .into_iter()
                .map(|state| world.layer(output, state))
                .collect();
            let arrangement = world.arrange(output);
            let work_area = world
                .desktop
                .output(output)
                .map(|output| output.work_area());
            assert!(
                work_area.is_some_and(|area| area.size.w >= 0
                    && area.size.h >= 0
                    && (area.size.w == 0 || area.size.h == 0 || screen.contains_rect(area))),
                "work area {work_area:?}"
            );
            for configure in &arrangement.configures {
                assert!(
                    configure.size.w >= 0 && configure.size.h >= 0,
                    "configured {configure:?}"
                );
            }
            for layer in layers {
                let closed = arrangement.closed.contains(&layer);
                assert_eq!(world.desktop.layer(layer).is_none(), closed, "{layer:?}");
            }
            let again = world.arrange(output);
            assert_eq!(again.configures, [], "arranging again configured");
            assert_eq!(again.closed, [], "arranging again closed");
            assert!(
                !again.work_area_changed,
                "arranging again moved the work area"
            );
        },
    );
}
