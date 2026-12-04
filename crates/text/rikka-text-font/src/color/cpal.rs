use crate::color::color_value::Color;
use crate::parse::array::Array;
use crate::parse::bytes::Bytes;
use crate::sfnt::font::Font;
use crate::sfnt::table_id::TableId;

const NO_NAME: u16 = 0xFFFF;
const COLOR_RECORD_SIZE: usize = 4;

#[derive(Clone, Copy, Debug)]
pub struct Cpal<'a> {
    entry_count: u16,
    colors: &'a [u8],
    first_indices: Array<'a, u16>,
    labels: Option<Array<'a, u16>>,
}

#[derive(Clone, Copy, Debug)]
pub struct Palette<'a> {
    index: u16,
    colors: &'a [u8],
    label: Option<u16>,
}

impl<'a> Cpal<'a> {
    pub fn new(data: &'a [u8]) -> Option<Self> {
        let version = data.u16_at(0)?;
        let entry_count = data.u16_at(2)?;
        let palette_count = usize::from(data.u16_at(4)?);
        let record_count = usize::from(data.u16_at(6)?);
        let colors = data.range(data.u32_at(8)? as usize, record_count * COLOR_RECORD_SIZE)?;
        let first_indices = data.array::<u16>(12, palette_count)?;
        let mut labels = None;
        if version >= 1 {
            let header = 12 + palette_count * 2;
            labels = data
                .offset32(0, header + 4)
                .and_then(|table| table.array::<u16>(0, palette_count));
        }
        Some(Self {
            entry_count,
            colors,
            first_indices,
            labels,
        })
    }

    #[inline]
    pub fn palette_count(&self) -> u16 {
        self.first_indices.len() as u16
    }

    #[inline]
    pub fn entry_count(&self) -> u16 {
        self.entry_count
    }

    pub fn palette(&self, index: u16) -> Option<Palette<'a>> {
        let first = usize::from(self.first_indices.get(usize::from(index))?);
        let colors = self.colors.range(
            first * COLOR_RECORD_SIZE,
            usize::from(self.entry_count) * COLOR_RECORD_SIZE,
        )?;
        Some(Palette {
            index,
            colors,
            label: self
                .labels
                .and_then(|labels| labels.get(usize::from(index)))
                .filter(|&name| name != NO_NAME),
        })
    }

    pub fn palettes(&self) -> impl Iterator<Item = Palette<'a>> + use<'a> {
        let cpal = *self;
        (0..self.palette_count()).filter_map(move |index| cpal.palette(index))
    }
}

impl<'a> Palette<'a> {
    #[inline]
    pub fn index(&self) -> u16 {
        self.index
    }

    #[inline]
    pub fn len(&self) -> u16 {
        (self.colors.len() / COLOR_RECORD_SIZE) as u16
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.colors.is_empty()
    }

    #[inline]
    pub fn color(&self, entry: u16) -> Option<Color> {
        let [b, g, r, a] = self
            .colors
            .chunk::<4>(usize::from(entry) * COLOR_RECORD_SIZE)?;
        Some(Color { r, g, b, a })
    }

    pub fn colors(&self) -> impl ExactSizeIterator<Item = Color> + use<'a> {
        let palette = *self;
        (0..self.len()).map(move |entry| palette.color(entry).unwrap_or_default())
    }

    #[inline]
    pub fn label(&self) -> Option<u16> {
        self.label
    }
}

impl<'a> Font<'a> {
    pub fn cpal(&self) -> Option<Cpal<'a>> {
        Cpal::new(self.table_data(TableId::Cpal)?)
    }
}
