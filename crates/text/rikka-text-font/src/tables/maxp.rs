use crate::parse::bytes::Bytes;
use crate::sfnt::font::Font;
use crate::sfnt::table_id::TableId;

#[derive(Clone, Copy, Debug)]
pub struct Maxp<'a> {
    data: &'a [u8],
}

impl<'a> Maxp<'a> {
    pub fn new(data: &'a [u8]) -> Option<Self> {
        data.range(0, 6)?;
        Some(Self { data })
    }

    pub fn glyph_count(&self) -> u16 {
        self.data.u16_at(4).unwrap_or(0)
    }
}

impl<'a> Font<'a> {
    pub fn maxp(&self) -> Option<Maxp<'a>> {
        Maxp::new(self.table_data(TableId::Maxp)?)
    }
}
