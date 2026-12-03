use crate::pen::Pen;

const COLUMNS: f32 = 2.0;
const ROWS: f32 = 4.0;

const DOTS: [(u8, f32, f32); 8] = [
    (1, 0.0, 0.0),
    (1 << 1, 0.0, 1.0),
    (1 << 2, 0.0, 2.0),
    (1 << 3, 1.0, 0.0),
    (1 << 4, 1.0, 1.0),
    (1 << 5, 1.0, 2.0),
    (1 << 6, 0.0, 3.0),
    (1 << 7, 1.0, 3.0),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Dots(u8);

impl Dots {
    pub(crate) fn of(glyph: char) -> Option<Dots> {
        let pattern = u32::from(glyph).checked_sub(u32::from('⠀'))?;
        u8::try_from(pattern).ok().map(Dots)
    }

    pub(crate) fn draw(self, pen: &mut Pen) {
        let (width, height) = (pen.width(), pen.height());
        let pitch_x = width / COLUMNS;
        let pitch_y = height / ROWS;
        let size = (pitch_x / 2.0).min(pitch_y / 2.0).floor().max(1.0);
        for (bit, column, row) in DOTS {
            if self.0 & bit == 0 {
                continue;
            }
            let left = ((column + 0.5) * pitch_x - size / 2.0).round();
            let top = ((row + 0.5) * pitch_y - size / 2.0).round();
            pen.rect(left, top, left + size, top + size);
        }
    }
}
