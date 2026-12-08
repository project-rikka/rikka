use rikka_input::win32::{
    VK_ATTN, VK_OEM_ATTN, VK_OEM_AUTO, VK_OEM_BACKTAB, VK_OEM_COPY, VK_OEM_ENLW, VK_OEM_FINISH,
    WHEEL_PAGE, key_code, releases_on_press, wheel_offset,
};
use rikka_types::{KeyCode, Point, SCROLL_LINE};

#[test]
fn scan_codes_become_evdev_codes() {
    for (scan, extended, evdev) in [
        (0x01, false, 1),
        (0x1E, false, 30),
        (0x2F, false, 47),
        (0x1D, false, 29),
        (0x1D, true, 97),
        (0x38, true, 100),
        (0x1C, true, 96),
        (0x35, true, 98),
        (0x37, true, 99),
        (0x45, true, 69),
        (0x45, false, 119),
        (0x47, true, 102),
        (0x48, true, 103),
        (0x53, true, 111),
        (0x5B, true, 125),
        (0x5D, true, 127),
        (0x57, false, 87),
        (0x58, false, 88),
        (0x64, false, 183),
        (0x6E, false, 193),
        (0x76, false, 194),
        (0x70, false, 93),
        (0x73, false, 89),
        (0x79, false, 92),
        (0x7B, false, 94),
        (0x7D, false, 124),
        (0x6A, true, 158),
    ] {
        assert_eq!(
            key_code(scan, extended),
            KeyCode::from_evdev(evdev),
            "scan {scan:#x} extended {extended}"
        );
    }
    assert_eq!(key_code(0x2A, true), KeyCode::UNKNOWN);
}

#[test]
fn japanese_mode_keys_release_with_their_press() {
    for (virtual_key, releases) in [
        (VK_OEM_AUTO, true),
        (VK_OEM_ENLW, true),
        (VK_OEM_ATTN, true),
        (VK_OEM_FINISH, true),
        (VK_OEM_COPY, true),
        (VK_OEM_BACKTAB, true),
        (VK_ATTN, true),
        (0x10, false),
        (0x14, false),
        (0x15, false),
        (0x19, false),
        (0xC0, false),
        (0xE5, false),
        (0xEF, false),
        (0xF7, false),
    ] {
        assert_eq!(
            releases_on_press(virtual_key),
            releases,
            "virtual key {virtual_key:#x}"
        );
    }
}

#[test]
fn wheel_notches_scroll_like_wayland_wheels() {
    for (delta, lines, horizontal, offset) in [
        (120, 3, false, Point::new(0.0, -SCROLL_LINE)),
        (-120, 3, false, Point::new(0.0, SCROLL_LINE)),
        (60, 3, false, Point::new(0.0, -SCROLL_LINE / 2.0)),
        (120, 6, false, Point::new(0.0, -2.0 * SCROLL_LINE)),
        (120, WHEEL_PAGE, false, Point::new(0.0, -SCROLL_LINE)),
        (120, 3, true, Point::new(SCROLL_LINE, 0.0)),
    ] {
        assert_eq!(
            wheel_offset(delta, lines, horizontal),
            offset,
            "delta {delta}"
        );
    }
}
