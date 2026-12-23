mod support;

use rikka_embed::Embed;
use rikka_types::{KeyCode, KeyLocation, Modifiers, Point, PointerButton};
use rikka_ui::Event;
use rikka_wayland_client::xdg_positioner::{Anchor, ConstraintAdjustment, Gravity};

use crate::support::{Pane, Program};

const PANE: (f32, f32) = (640.0, 480.0);
const BTN_LEFT: u32 = 0x110;
const KEY_A: u32 = 30;

#[test]
fn a_program_fills_the_view_and_hears_the_person() {
    let mut pane = Pane::new(PANE);
    let mut program = Program::start(pane.embed());
    let window = program.open("Picture");
    assert_eq!(program.received.sizes.last(), Some(&(640, 480)));
    assert_eq!(program.received.capabilities, [Vec::<u8>::new()]);
    pane.until("the window is listed", |embed| {
        embed
            .windows()
            .iter()
            .any(|window| window.title == "Picture")
    });

    let at = Point::new(120.0, 45.0);
    pane.send(Event::PointerPressed {
        position: at,
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
    });
    pane.send(Event::KeyPressed {
        key: rikka_types::Key::Char('a'),
        code: KeyCode::from_evdev(KEY_A),
        location: KeyLocation::Standard,
        modifiers: Modifiers::NONE,
    });
    program.until("the click and the key arrive", |received| {
        received.buttons == [(BTN_LEFT, (120.0, 45.0))] && received.keys == [KEY_A]
    });

    window.close();
    program.roundtrip();
    pane.until("the closed window is gone", |embed| {
        embed.windows().is_empty()
    });
}

#[test]
fn a_window_too_large_for_the_view_is_shown_smaller() {
    let mut pane = Pane::new(PANE);
    let mut program = Program::start(pane.embed());
    let _window = program.open_at_least("Wide", (1280, 300));
    assert_eq!(program.received.sizes.last(), Some(&(1280, 960)));

    pane.send(Event::PointerPressed {
        position: Point::new(320.0, 100.0),
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
    });
    program.until("the click lands where it is seen", |received| {
        received.buttons == [(BTN_LEFT, (640.0, 200.0))]
    });
}

#[test]
fn windows_get_the_least_room_however_small_the_view() {
    let mut pane = Pane::showing(Embed::builder().at_least(1280, 720), (640.0, 360.0));
    let mut program = Program::start(pane.embed());
    let _window = program.open("Roomy");
    assert_eq!(program.received.sizes.last(), Some(&(1280, 720)));

    pane.send(Event::PointerPressed {
        position: Point::new(320.0, 100.0),
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
    });
    program.until("the click lands where it is seen", |received| {
        received.buttons == [(BTN_LEFT, (640.0, 200.0))]
    });
}

#[test]
fn a_menu_stays_inside_the_view() {
    let pane = Pane::new(PANE);
    let mut program = Program::start(pane.embed());
    let window = program.open("Menus");
    let menu = program.popup(&window, (200, 100), (600, 460, 10, 10), |positioner| {
        positioner.set_anchor(Anchor::BottomRight);
        positioner.set_gravity(Gravity::BottomRight);
        positioner.set_constraint_adjustment(
            ConstraintAdjustment::SLIDE_X | ConstraintAdjustment::SLIDE_Y,
        );
    });
    assert_eq!(program.received.popups, [(440, 380, 200, 100)]);
    drop(menu);
}

#[test]
fn frames_go_on_while_nothing_shows_the_view() {
    let pane = Pane::new(PANE);
    let mut program = Program::start(pane.embed());
    let window = program.open("Hidden");
    window.ask_frame();
    program.until("an unseen window still gets its frame", |received| {
        received.frames == 1
    });
}
