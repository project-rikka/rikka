use std::fmt::Write as _;

use crate::support::{at, close, developed, flat, picture};
use rikka_image_edit::{Channel, ColorLookup, Level, Levels, Recipe};

#[test]
fn levels_match_photoshop() {
    let levels = Levels::new().channel(Channel::Composite, Level::new().input(0.2, 0.6));
    let leveled = developed(&flat(2, 2, [102, 51, 200, 255]), Recipe::new().then(levels));
    let [r, g, b, _] = at(&leveled, 0, 0);
    assert!(close(r, 128, 1), "{r}");
    assert_eq!(g, 0);
    assert_eq!(b, 255);
}

#[test]
fn identity_cube_lut_is_noop_and_garbage_rejected() {
    let mut text = String::from("LUT_3D_SIZE 2\n");
    for b in 0..2 {
        for g in 0..2 {
            for r in 0..2 {
                writeln!(text, "{r} {g} {b}").expect("write to String");
            }
        }
    }
    let lookup = ColorLookup::parse(&text).expect("valid cube file");
    let source = picture(4, 4, |x, y| [(x * 60) as u8, (y * 60) as u8, 90, 255]);
    let looked = developed(&source, Recipe::new().then(lookup));
    for (a, b) in crate::support::rgba(&looked)
        .iter()
        .zip(crate::support::rgba(&source))
    {
        assert!(close(*a, b, 1));
    }

    assert!(ColorLookup::parse("hello").is_err());
}
