use rikka_types::{Lens, LensBevel, Size};

#[test]
fn bevel_never_bends_past_the_middle_of_its_glass() {
    let lens = Lens::new();
    for size in [
        Size::new(1600.0, 900.0),
        Size::new(800.0, 40.0),
        Size::new(24.0, 24.0),
        Size::new(2.0, 300.0),
        Size::new(0.0, 0.0),
    ] {
        for lens in [lens, lens.with_depth(400.0), lens.with_ior(2.4)] {
            let half = size.min_side() * 0.5;
            let bevel = lens.bevel_for(size);
            assert!(bevel.width <= half, "{size:?}: {bevel:?}");
            assert!(bevel.displacement <= half, "{size:?}: {bevel:?}");
        }
    }
}

#[test]
fn larger_glass_is_thicker_until_the_full_bevel_fits() {
    let lens = Lens::new();
    let [small, medium, large, larger] =
        [20.0, 40.0, 200.0, 2000.0].map(|side| lens.bevel_for(Size::new(side, side)).displacement);
    assert!(small < medium && medium < large);
    assert_eq!(large, larger);
}

#[test]
fn flat_glass_does_not_bend() {
    let roomy = Size::new(800.0, 600.0);
    let lens = Lens::new();
    for flat in [
        lens.with_bevel(0.0),
        lens.with_depth(0.0),
        lens.with_ior(1.0),
    ] {
        assert_eq!(flat.bevel_for(roomy), LensBevel::NONE);
    }
}
