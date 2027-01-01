use rikka_nt_measures::caption::{Bar, Button, Buttons, Sizing};
use rikka_nt_measures::geometry::{Point, Rect};

const AREA: Rect = Rect {
    left: 200,
    top: 0,
    right: 308,
    bottom: 31,
};
const EVERY: Option<Sizing> = Some(Sizing {
    can_minimize: true,
    can_maximize: true,
});

fn buttons(sizing: Option<Sizing>) -> Buttons {
    Buttons {
        area: AREA,
        sizing,
        is_maximized: false,
    }
}

#[test]
fn a_point_reaches_the_button_under_it() {
    let fixed = Some(Sizing {
        can_minimize: true,
        can_maximize: false,
    });
    let cases = [
        ("the first", EVERY, (200, 0), Some(Button::Minimize)),
        ("the second", EVERY, (236, 30), Some(Button::Maximize)),
        ("the last", EVERY, (307, 15), Some(Button::Close)),
        ("below the bar", EVERY, (307, 31), None),
        ("beside the buttons", EVERY, (199, 15), None),
        ("one that cannot be used", fixed, (250, 15), None),
        ("the only one", None, (210, 15), Some(Button::Close)),
    ];
    for (case, sizing, (x, y), expected) in cases {
        assert_eq!(buttons(sizing).at(Point { x, y }), expected, "{case}");
    }
}

#[test]
fn the_bar_shows_its_buttons_over_what_stands_behind_it() {
    let bar = |hovered, is_dark| Bar {
        buttons: Some(buttons(EVERY)),
        hovered,
        is_dark,
        dots: 96,
    };
    let in_the_cross = Point { x: 290, y: 15 };
    let beside_the_cross = Point { x: 274, y: 2 };
    let outside = Point { x: 10, y: 10 };
    let cases = [
        ("the bar", bar(None, false), outside, 0, 0xfff3_f3f3),
        ("the dark bar", bar(None, true), outside, 0, 0xff20_2020),
        (
            "a backdrop",
            bar(None, false),
            outside,
            0x8040_4040,
            0x8040_4040,
        ),
        ("the cross", bar(None, false), in_the_cross, 0, 0xff1a_1a1a),
        (
            "beside the cross",
            bar(None, false),
            beside_the_cross,
            0,
            0xfff3_f3f3,
        ),
        (
            "a hovered close button",
            bar(Some(Button::Close), false),
            beside_the_cross,
            0,
            0xffc4_2b1c,
        ),
        (
            "the cross of a hovered close button",
            bar(Some(Button::Close), false),
            in_the_cross,
            0,
            0xffff_ffff,
        ),
    ];
    for (case, bar, at, behind, expected) in cases {
        assert_eq!(bar.color(at, behind), expected, "{case}");
    }
}
