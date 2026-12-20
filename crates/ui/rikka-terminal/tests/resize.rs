use rikka_types::{Point, Size};

use crate::support::{Running, alone};

const WIDTH: f32 = 640.0;

#[test]
fn resizing_keeps_every_line_in_its_row() {
    let _alone = alone();
    let mut running = Running::start("seq 1 120; printf 'ready'; exec cat");
    running.wait_shown("ready");

    for height in [200.0, 520.0, 260.0, 600.0, 330.0, 640.0] {
        running.resize(Size::new(WIDTH, height));
        assert_eq!(running.rows(), running.fresh_rows(), "at height {height}");
    }
}

#[test]
fn shrinking_under_the_pointer_keeps_the_hovered_link_in_the_grid() {
    let _alone = alone();
    let mut running = Running::start("printf 'https://example.com/%0400d\\nready'; exec cat");
    running.wait_shown("ready");

    let wide = Size::new(WIDTH, 400.0);
    for (pointer, narrow) in [
        (Point::new(WIDTH - 1.0, 1.0), Size::new(320.0, 400.0)),
        (Point::new(WIDTH - 1.0, 399.0), Size::new(WIDTH, 120.0)),
        (Point::new(WIDTH - 1.0, 399.0), Size::new(200.0, 80.0)),
    ] {
        running.resize(wide);
        running.hover(pointer);
        running.settle();
        running.resize(narrow);
        assert!(
            running.rows().iter().any(|row| row.contains("ready")),
            "at {narrow:?}"
        );
    }
}
