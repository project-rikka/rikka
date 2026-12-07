use rikka_brightness::{Control, Display, Keyboard};

fn display(control: Control, level: f32) -> Display {
    Display {
        id: "card1-eDP-1".to_owned(),
        connector: "eDP-1".to_owned(),
        name: None,
        control,
        level,
    }
}

#[test]
fn display_steps_on_grid_within_range() {
    for (control, level, steps, step, expected) in [
        (Control::Backlight, 0.537, 1.0, 0.05, 0.6),
        (Control::Backlight, 0.537, 1.0, 0.01, 0.55),
        (Control::Backlight, 0.97, 1.0, 0.05, 1.0),
        (Control::Backlight, 0.03, -1.0, 0.05, 0.01),
        (Control::Ddc, 0.03, -1.0, 0.05, 0.0),
    ] {
        let stepped = display(control, level).stepped(steps, step);
        assert!(
            (stepped - expected).abs() < 1e-4,
            "{control:?} {level} by {steps}×{step} gave {stepped}, not {expected}"
        );
    }
}

#[test]
fn display_matches_bare_and_card_names() {
    let panel = display(Control::Backlight, 0.5);
    assert!(panel.is_on("eDP-1"));
    assert!(panel.is_on("card1-eDP-1"));
    assert!(!panel.is_on("HDMI-A-1"));
}

#[test]
fn keyboard_steps_and_toggles_back_to_last_level() {
    let keyboard = Keyboard {
        level: 2,
        maximum: 3,
        lit: 2,
    };
    assert_eq!(keyboard.stepped(1), 3);
    assert_eq!(keyboard.stepped(5), 3);
    assert_eq!(keyboard.stepped(-5), 0);
    assert_eq!(keyboard.toggled(), 0);
    let off = Keyboard {
        level: 0,
        ..keyboard
    };
    assert_eq!(off.toggled(), 2);

    let fine = Keyboard {
        level: 100,
        maximum: 255,
        lit: 100,
    };
    assert_eq!(fine.stepped(1), 112);
}
