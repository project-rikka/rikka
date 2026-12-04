use crate::icon_files;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum IconFont {
    #[default]
    MaterialSymbols,
    FontAwesomeBrands,
    #[cfg(unix)]
    NerdSymbols,
}

impl IconFont {
    pub const fn file(self) -> &'static str {
        match self {
            Self::MaterialSymbols => "MaterialSymbolsRounded.ttf",
            Self::FontAwesomeBrands => "FontAwesomeBrands.otf",
            #[cfg(unix)]
            Self::NerdSymbols => "SymbolsNerdFontMono.ttf",
        }
    }

    #[must_use]
    pub fn covers(self, glyph: char) -> bool {
        icon_files::font(self)
            .and_then(|font| font.charmap()?.map(u32::from(glyph)))
            .is_some_and(|found| found.0 != 0)
    }

    pub(crate) const fn middle(self) -> f32 {
        match self {
            Self::MaterialSymbols => 0.5,
            Self::FontAwesomeBrands => 0.375,
            #[cfg(unix)]
            Self::NerdSymbols => 0.3,
        }
    }
}
