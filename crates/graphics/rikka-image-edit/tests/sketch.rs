use rikka_image_edit::{Mark, Sketch, Tool};
use rikka_types::{Color, Point};

fn stroke(sketch: &mut Sketch, from: f32) {
    let mut mark = Mark::new(Tool::Pen, Color::WHITE, 4.0, Point::new(from, 0.0));
    mark.extend_to(Point::new(from, 100.0));
    sketch.push(mark);
}

#[test]
fn undo_redo_until_new_mark() {
    let mut sketch = Sketch::new();
    let first = sketch.revision();
    stroke(&mut sketch, 10.0);
    stroke(&mut sketch, 20.0);
    assert_ne!(sketch.revision(), first);

    assert!(sketch.undo());
    assert_eq!(sketch.marks().len(), 1);
    assert!(sketch.redo());
    assert_eq!(sketch.marks().len(), 2);
    assert!(!sketch.redo(), "redo stack empty");

    assert!(sketch.undo());
    stroke(&mut sketch, 30.0);
    assert!(!sketch.can_redo());
    assert_eq!(sketch.marks().len(), 2);
}
