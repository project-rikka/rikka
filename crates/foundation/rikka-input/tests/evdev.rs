use rikka_input::evdev::{BTN_LEFT, BTN_STYLUS, BTN_STYLUS2, BTN_STYLUS3, key_code, tool_button};
use rikka_types::{Key, PointerButton};

#[test]
fn characters_come_from_the_key_that_types_them_with_or_without_shift() {
    for (plain, shifted) in [('2', '@'), ('1', '!'), ('a', 'A'), ('\'', '"'), ('\\', '|')] {
        let code = key_code(Key::Char(plain));
        assert!(code.is_some());
        assert_eq!(key_code(Key::Char(shifted)), code);
    }
    assert_eq!(key_code(Key::Char('é')), None);
}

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
