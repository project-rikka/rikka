use rikka_compositor_geometry::{Logical, Point, Rect, Size};
use rikka_compositor_snap::{Along, Edged, at_edge, pulled, shift, templates};
use rikka_compositor_tiling::Edges;
use rikka_test_property::{Source, check};

fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect<i32, Logical> {
    Rect::new((x, y).into(), (w, h).into())
}

fn assert_tiles(area: Rect<i32, Logical>, rects: &[Rect<i32, Logical>]) {
    let covered: i64 = rects
        .iter()
        .map(|rect| i64::from(rect.size.w) * i64::from(rect.size.h))
        .sum();
    assert_eq!(
        covered,
        i64::from(area.size.w) * i64::from(area.size.h),
        "{rects:?} cover {area:?}"
    );
    for (index, rect) in rects.iter().enumerate() {
        assert!(area.contains_rect(*rect), "{rect:?} in {area:?}");
        for other in &rects[index + 1..] {
            assert!(!rect.overlaps(*other), "{rect:?} over {other:?}");
        }
    }
}

#[derive(Debug)]
struct Snapping {
    area: Rect<i32, Logical>,
    template: usize,
    zone: usize,
    edge: Edges,
    delta: i32,
    minima: Vec<Size<i32, Logical>>,
}

fn snapping(source: &mut Source) -> Snapping {
    Snapping {
        area: rect(
            source.int(-4000..=4000),
            source.int(-4000..=4000),
            source.int(320..=8000),
            source.int(240..=8000),
        ),
        template: source.below(8),
        zone: source.below(4),
        edge: source.pick(&[Edges::LEFT, Edges::RIGHT, Edges::TOP, Edges::BOTTOM]),
        delta: source.int(-6000..=6000),
        minima: source.vec(0..=4, |source| {
            Size::from((source.int(0..=2000), source.int(0..=2000)))
        }),
    }
}

#[test]
fn zones_and_moved_dividers_tile_the_area_exactly() {
    check(snapping, |snapping| {
        let area = snapping.area;
        let layouts = templates(area.size);
        let layout = layouts[snapping.template % layouts.len()];
        let zones: Vec<_> = layout.zones(area).collect();
        assert_tiles(area, &zones);
        for (index, zone) in zones.iter().enumerate() {
            assert_eq!(layout.zone(area, index), *zone);
        }
        let zone = snapping.zone % zones.len();
        let Some(divider) = pulled(&zones, zone, snapping.edge) else {
            return;
        };
        let moved: Vec<_> = shift(&zones, &snapping.minima, divider, snapping.delta)
            .into_iter()
            .zip(&zones)
            .map(|(moved, zone)| moved.unwrap_or(*zone))
            .collect();
        assert_tiles(area, &moved);
        for (index, (now, was)) in moved.iter().zip(&zones).enumerate() {
            let least = snapping.minima.get(index).copied().unwrap_or_default();
            let (span, was, least) = match divider.along {
                Along::Vertical => (now.size.w, was.size.w, least.w),
                Along::Horizontal => (now.size.h, was.size.h, least.h),
            };
            assert!(
                span >= least.max(1).min(was),
                "zone {index} squeezed to {span} below its least {least}"
            );
        }
    });
}

#[test]
fn edges_and_corners_pick_zones() {
    let screen = rect(0, 0, 1920, 1080);
    let area = rect(0, 40, 1920, 1040);
    let zone_at = |x: f64, y: f64| match at_edge(screen, area, Point::from((x, y)))? {
        Edged::Maximize => Some(area),
        Edged::Zone { layout, zone } => Some(layout.zone(area, zone)),
    };
    let cases = [
        ((960.0, 44.0), Some(area)),
        ((960.0, 60.0), None),
        ((2.0, 560.0), Some(rect(0, 40, 960, 1040))),
        ((1918.0, 560.0), Some(rect(960, 40, 960, 1040))),
        ((2.0, 100.0), Some(rect(0, 40, 960, 520))),
        ((1918.0, 100.0), Some(rect(960, 40, 960, 520))),
        ((2.0, 1070.0), Some(rect(0, 560, 960, 520))),
        ((1918.0, 1070.0), Some(rect(960, 560, 960, 520))),
        ((960.0, 560.0), None),
        ((-20.0, 560.0), None),
    ];
    for (at, zone) in cases {
        assert_eq!(zone_at(at.0, at.1), zone, "{at:?}");
    }
    assert!(matches!(
        at_edge(screen, area, Point::from((960.0, 44.0))),
        Some(Edged::Maximize)
    ));
    assert_eq!(
        at_edge(screen, rect(0, 0, 0, 0), Point::from((0.0, 0.0))),
        None
    );
}
