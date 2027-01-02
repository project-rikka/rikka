use rikka_nt_measures::geometry::Rect;
use rikka_nt_measures::view::View;

const AREA: Rect = Rect {
    left: 100,
    top: 50,
    right: 300,
    bottom: 150,
};

#[test]
fn pictures_show_the_part_that_is_in_sight() {
    let clip = |left, top, right, bottom| Some(Rect::new(left, top, right, bottom));
    let cases = [
        ("all of it", None, [200, 100], None, Some((AREA, None))),
        (
            "half of it",
            clip(200, 0, 900, 900),
            [200, 100],
            None,
            Some((
                Rect::new(200, 50, 300, 150),
                Some([100.0, 0.0, 100.0, 100.0]),
            )),
        ),
        (
            "half of it, drawn twice as large",
            clip(200, 0, 900, 900),
            [100, 50],
            None,
            Some((Rect::new(200, 50, 300, 150), Some([50.0, 0.0, 50.0, 50.0]))),
        ),
        (
            "edges between the steps",
            clip(101, 0, 299, 900),
            [200, 100],
            Some([0.0, 0.0, 3.0, 100.0]),
            Some((
                Rect::new(101, 50, 299, 150),
                Some([3.0 / 256.0, 0.0, 762.0 / 256.0, 100.0]),
            )),
        ),
        ("out of sight", clip(0, 0, 90, 40), [200, 100], None, None),
        (
            "out of sight with a part",
            clip(0, 0, 90, 40),
            [200, 100],
            Some([10.0, 10.0, 60.0, 60.0]),
            None,
        ),
        (
            "a part that begins before the picture",
            None,
            [200, 100],
            Some([-50.0, 0.0, 150.0, 100.0]),
            Some((Rect::new(150, 50, 300, 150), Some([0.0, 0.0, 150.0, 100.0]))),
        ),
        (
            "a part wholly before the picture",
            None,
            [200, 100],
            Some([-300.0, 0.0, -100.0, 100.0]),
            None,
        ),
        (
            "a part of a larger picture",
            None,
            [200, 100],
            Some([0.0, 0.0, 400.0, 100.0]),
            Some((AREA, None)),
        ),
        (
            "a part without width",
            None,
            [200, 100],
            Some([20.0, 0.0, 20.0, 100.0]),
            None,
        ),
    ];
    for (name, clip, size, part, expected) in cases {
        let expected = expected.map(|(area, source)| View { area, source });
        assert_eq!(View::of(AREA, clip, size, part), expected, "{name}");
    }
}
