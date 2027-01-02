use rikka_nt_measures::stacking::Kin::{Foreground, Other, Own};
use rikka_nt_measures::stacking::place_in_background;

#[test]
fn a_program_in_the_background_stays_behind_the_foreground() {
    for (others, place) in [
        (&[][..], 0),
        (&[Other, Other], 0),
        (&[Foreground, Other], 1),
        (&[Foreground, Other, Foreground, Other], 3),
        (&[Foreground, Other, Own, Foreground], 2),
        (&[Own, Foreground], 0),
    ] {
        let found = place_in_background(others.iter().copied());
        assert_eq!(found, place, "{others:?}");
    }
}
