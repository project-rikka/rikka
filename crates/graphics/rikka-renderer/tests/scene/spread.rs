use rikka_renderer::{Blur, Spread};
use rikka_types::{CornerRadii, Lens, Point, Rect, RoundedRect};

#[test]
fn wide_pane_lens_spread_covers_inward_bulge_refraction() {
    let pane = RoundedRect::new(
        Rect::new(0.0, 0.0, 1200.0, 80.0),
        CornerRadii::uniform(20.0),
    );
    let blur = Blur::new(3.2);
    let lens = Lens::new();
    let spread = Spread::new(pane, &blur, Some(lens), None);

    let changed = Rect::new(1078.0, 250.0, 10.0, 10.0);
    let mut stale = Vec::new();
    spread.stale_regions(changed, &mut stale);

    let rim_pixel = Point::new(1110.5, 79.5);
    assert!(
        stale.iter().any(|rect| rect.contains(rim_pixel)),
        "inward bulge + outward bevel rim pixel {rim_pixel:?} must be covered by {stale:?}"
    );
}
