use crate::cff::cff1;
use crate::cff::cff2;
use crate::cff::operands::Operands;
use crate::cff::subfont::Subfonts;
use crate::sfnt::font::{Font, FontIdentity};
use crate::sfnt::table_id::TableId;

#[derive(Debug, Default)]
pub(crate) struct CffCache {
    font: Option<FontIdentity>,
    layout: Option<Layout>,
    subfonts: Subfonts,
    operands: Operands,
}

pub(crate) struct Resolved<'a, 'c> {
    pub(crate) table: &'a [u8],
    pub(crate) layout: Layout,
    pub(crate) subfonts: &'c mut Subfonts,
    pub(crate) operands: &'c mut Operands,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Layout {
    Cff(cff1::Layout),
    Cff2(cff2::Layout),
}

impl CffCache {
    pub(crate) fn resolve<'a>(&mut self, font: &Font<'a>) -> Option<Resolved<'a, '_>> {
        let (table, cff2) = match font.table_data(TableId::Cff2) {
            Some(table) => (table, true),
            None => (font.table_data(TableId::Cff)?, false),
        };
        if self.font != Some(font.identity()) {
            self.font = Some(font.identity());
            self.layout = if cff2 {
                cff2::Layout::parse(table).map(Layout::Cff2)
            } else {
                cff1::Layout::parse(table).map(Layout::Cff)
            };
            self.subfonts.clear();
            self.operands.regions.invalidate();
        }
        Some(Resolved {
            table,
            layout: self.layout?,
            subfonts: &mut self.subfonts,
            operands: &mut self.operands,
        })
    }
}
