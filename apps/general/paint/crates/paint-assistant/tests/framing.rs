use paint_assistant::{Framing, Rect};

fn rect(left: u32, top: u32, width: u32, height: u32) -> Rect {
    Rect {
        left,
        top,
        width,
        height,
    }
}

#[test]
fn framing_maps_document_to_image_pixels() {
    let framing = Framing::fit(rect(100, 50, 400, 200), 800, 1);
    assert_eq!(framing.image_x(100.0), 0.0);
    assert_eq!(framing.image_x(300.0), 400.0);
    assert_eq!(framing.image_y(150.0), 200.0);
    let mapping = framing.mapping();
    assert!(
        mapping.contains("x 100–500") && mapping.contains("y 50–250"),
        "{mapping}"
    );
    assert!(mapping.contains("scale 2"), "{mapping}");
}
