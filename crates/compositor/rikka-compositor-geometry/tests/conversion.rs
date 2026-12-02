use rikka_compositor_geometry::{Buffer, Logical, Point, Rect, Size, Transform};

#[test]
fn logical_to_buffer_scaled_and_rotated() {
    let area = Size::<i32, Logical>::from((100, 50));
    let rect = Rect::<i32, Logical>::new((10, 5).into(), (20, 10).into());
    let buffer = rect.to_buffer(2, Transform::Rotate90, &area);
    assert_eq!(
        buffer,
        Rect::<i32, Buffer>::new((10, 140).into(), (20, 40).into())
    );
    assert_eq!(
        area.to_buffer(2, Transform::Rotate90),
        Size::from((100, 200))
    );
    let point = Point::<i32, Logical>::from((10, 5));
    assert_eq!(
        point.to_buffer(2, Transform::Rotate90, &area),
        Point::<i32, Buffer>::from((10, 180))
    );
}

#[test]
fn buffer_round_trip_every_transform() {
    let area = Size::<i32, Logical>::from((100, 50));
    let rect = Rect::<i32, Logical>::new((10, 5).into(), (20, 10).into());
    for transform in Transform::ALL {
        let buffer_area = area.to_buffer(2, transform);
        let buffer = rect.to_buffer(2, transform, &buffer_area.to_logical(2, transform));
        assert_eq!(
            buffer.to_logical(2, transform, &buffer_area),
            rect,
            "{transform:?}"
        );
    }
}
