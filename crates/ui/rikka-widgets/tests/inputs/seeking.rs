use std::time::Duration;

use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::{Key, KeyCode, KeyLocation, Modifiers, Point, PointerButton, Size};
use rikka_ui::*;
use rikka_widgets::{column, *};

const VIEW: Size = Size::new(400.0, 100.0);
const WIDTH: f32 = 206.0;
const LANE: f32 = 6.0;
const LENGTH: Duration = Duration::from_secs(100);
const PLAYING: Duration = Duration::from_secs(10);
const SLACK: f32 = 0.6;

#[derive(State)]
struct Player {
    sought: Vec<Duration>,
    scrubbed: Vec<Duration>,
}

fn player(_: &Player) -> impl View {
    column! {
        seek_bar(PLAYING, LENGTH)
            .on_seek(|player: &mut Player, to: Duration| player.sought.push(to))
            .on_scrub(|player: &mut Player, at: Duration| player.scrubbed.push(at))
            .width(WIDTH);
    }
    .fill()
}

fn along(fraction: f32) -> Point {
    Point::new(LANE + (WIDTH - LANE * 2.0) * fraction, 12.0)
}

fn seconds(durations: &[Duration]) -> Vec<f32> {
    durations
        .iter()
        .map(|duration| duration.as_secs_f32())
        .collect()
}

fn close(found: &[f32], expected: &[f32]) -> bool {
    found.len() == expected.len()
        && found
            .iter()
            .zip(expected)
            .all(|(found, expected)| (found - expected).abs() < SLACK)
}

#[test]
fn dragging_scrubs_and_release_seeks_where_keys_continue() {
    let mut scene = Scene::new();
    let state = Player {
        sought: Vec::new(),
        scrubbed: Vec::new(),
    };
    let mut ui = TypedUi::new(state, player, Theme::dark());
    ui.set_viewport(VIEW, 1.0);
    ui.render(&mut scene);

    ui.handle_event(Event::PointerMoved(along(0.25)));
    ui.handle_event(Event::PointerPressed {
        position: along(0.25),
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
    });
    ui.render(&mut scene);
    ui.handle_event(Event::PointerMoved(along(0.75)));
    ui.render(&mut scene);
    ui.handle_event(Event::PointerReleased {
        position: along(0.75),
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
    });
    ui.render(&mut scene);

    let scrubbed = seconds(&ui.state().scrubbed);
    assert!(close(&scrubbed, &[25.0, 75.0]), "scrubbed {scrubbed:?}");
    let sought = seconds(&ui.state().sought);
    assert!(close(&sought, &[75.0]), "sought {sought:?}");

    for key in [Key::ArrowLeft, Key::End] {
        ui.handle_event(Event::KeyPressed {
            key,
            code: KeyCode::UNKNOWN,
            location: KeyLocation::Standard,
            modifiers: Modifiers::NONE,
        });
        ui.render(&mut scene);
    }
    let sought = seconds(&ui.state().sought);
    assert!(close(&sought, &[75.0, 70.0, 100.0]), "sought {sought:?}");
}
