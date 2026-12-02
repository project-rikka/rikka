use rikka_input::evdev::{BTN_LEFT, BTN_STYLUS, BTN_STYLUS2, BTN_STYLUS3, tool_button};
use rikka_types::PointerButton;

#[test]
fn stylus_barrel_buttons_follow_desktop_convention() {
    for (code, button) in [
        (BTN_STYLUS, PointerButton::Secondary),
        (BTN_STYLUS2, PointerButton::Middle),
        (BTN_STYLUS3, PointerButton::Back),
        (BTN_LEFT, PointerButton::Primary),
    ] {
        assert_eq!(tool_button(code), button);
    }
}
