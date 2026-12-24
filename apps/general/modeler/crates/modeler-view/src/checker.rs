use rikka_contact_sheet::{Canvas, Corner};

const CELLS: u32 = 16;
const CELL: u32 = 64;
pub(crate) const SIZE: u32 = CELLS * CELL;

/// Squares numbered from the lower left, in colors that turn along u and brighten along v.
pub(crate) fn squares() -> Vec<u8> {
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (column, row) = (x / CELL, CELLS - 1 - y / CELL);
            let hue = column as f32 / CELLS as f32;
            let light = 0.45 + 0.4 * row as f32 / CELLS as f32;
            let strength = if (column + row).is_multiple_of(2) {
                0.55
            } else {
                0.2
            };
            rgba.extend(colored(hue, strength, light));
        }
    }
    if let Ok(mut canvas) = Canvas::new(&mut rgba, SIZE, SIZE) {
        for row in (0..CELLS).step_by(2) {
            for column in (0..CELLS).step_by(2) {
                let name = format!("{column},{row}");
                let left = i64::from(column * CELL + 8);
                let top = i64::from((CELLS - 1 - row) * CELL + 20);
                canvas.label(&name, 16.0, left, top, Corner::TopLeft);
            }
        }
    }
    rgba
}

/// A color by hue and strength, each from 0 to 1, around a lightness.
pub(crate) fn colored(hue: f32, strength: f32, light: f32) -> [u8; 4] {
    let channel = |shift: f32| {
        let wave = (std::f32::consts::TAU * (hue + shift)).cos() * 0.5;
        ((light + wave * strength).clamp(0.0, 1.0) * 255.0).round() as u8
    };
    [channel(0.0), channel(2.0 / 3.0), channel(1.0 / 3.0), 255]
}
