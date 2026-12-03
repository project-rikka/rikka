use rikka_types::Color;

use crate::preferences::list::Pref;

const DARK_THEME: &str = "ui.systemUsesDarkTheme";
const DARK_SUFFIX: &str = ".dark";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SystemColors {
    pub canvas: Color,
    pub canvas_text: Color,
    pub field: Color,
    pub field_text: Color,
    pub button: Color,
    pub button_text: Color,
    pub button_border: Color,
    pub button_hover: Color,
    pub button_active: Color,
    pub gray_text: Color,
    pub accent: Color,
    pub accent_text: Color,
    pub highlight: Color,
    pub highlight_text: Color,
    pub link: Color,
    pub visited_link: Color,
    pub mark: Color,
    pub mark_text: Color,
    pub scrollbar: Color,
    pub scrollbar_thumb: Color,
    pub scrollbar_thumb_hover: Color,
}

type Role = fn(&SystemColors) -> Color;

const SYSTEM_COLORS: [(&str, Role); 40] = [
    ("ui.window", |colors| colors.canvas),
    ("ui.windowtext", |colors| colors.canvas_text),
    ("ui.-moz-default-background-color", |colors| colors.canvas),
    ("ui.-moz-default-color", |colors| colors.canvas_text),
    ("ui.-moz-dialog", |colors| colors.canvas),
    ("ui.-moz-dialogtext", |colors| colors.canvas_text),
    ("ui.-moz-field", |colors| colors.field),
    ("ui.-moz-fieldtext", |colors| colors.field_text),
    ("ui.-moz-disabledfield", |colors| colors.field),
    ("ui.-moz-combobox", |colors| colors.button),
    ("ui.-moz-comboboxtext", |colors| colors.button_text),
    ("ui.buttonface", |colors| colors.button),
    ("ui.buttontext", |colors| colors.button_text),
    ("ui.buttonborder", |colors| colors.button_border),
    ("ui.-moz-buttonhoverface", |colors| colors.button_hover),
    ("ui.-moz_buttonhovertext", |colors| colors.button_text),
    ("ui.-moz_buttonhoverborder", |colors| colors.button_border),
    ("ui.-moz-buttonactiveface", |colors| colors.button_active),
    ("ui.-moz-buttonactivetext", |colors| colors.button_text),
    ("ui.-moz-buttonactiveborder", |colors| colors.button_border),
    ("ui.-moz-buttondisabledface", |colors| colors.field),
    ("ui.-moz-buttondisabledborder", |colors| {
        colors.button_border
    }),
    ("ui.threedlightshadow", |colors| colors.button_border),
    ("ui.threeddarkshadow", |colors| colors.button_border),
    ("ui.graytext", |colors| colors.gray_text),
    ("ui.highlight", |colors| colors.highlight),
    ("ui.highlighttext", |colors| colors.highlight_text),
    ("ui.selecteditem", |colors| colors.highlight),
    ("ui.selecteditemtext", |colors| colors.highlight_text),
    ("ui.accentcolor", |colors| colors.accent),
    ("ui.accentcolortext", |colors| colors.accent_text),
    ("ui.-moz-hyperlinktext", |colors| colors.link),
    ("ui.-moz-activehyperlinktext", |colors| colors.link),
    ("ui.-moz-visitedhyperlinktext", |colors| colors.visited_link),
    ("ui.mark", |colors| colors.mark),
    ("ui.marktext", |colors| colors.mark_text),
    ("ui.themedScrollbar", |colors| colors.scrollbar),
    ("ui.themedScrollbarThumb", |colors| colors.scrollbar_thumb),
    ("ui.themedScrollbarThumbHover", |colors| {
        colors.scrollbar_thumb_hover
    }),
    ("ui.themedScrollbarThumbActive", |colors| {
        colors.scrollbar_thumb_hover
    }),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SystemAppearance {
    pub dark: bool,
    pub colors: Option<SystemColors>,
}

impl SystemAppearance {
    pub(crate) fn prefs(&self) -> Vec<(String, Pref)> {
        let mut prefs = vec![(DARK_THEME.to_owned(), Pref::Int(i32::from(self.dark)))];
        for (name, role) in SYSTEM_COLORS {
            let value = |scheme_is_dark: bool| match self.colors {
                Some(colors) if scheme_is_dark == self.dark => Pref::Text(role(&colors).to_hex()),
                _ => Pref::Text(String::new()),
            };
            prefs.push((name.to_owned(), value(false)));
            prefs.push((format!("{name}{DARK_SUFFIX}"), value(true)));
        }
        prefs
    }
}
