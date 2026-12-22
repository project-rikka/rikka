use std::sync::Arc;

use alacritty_terminal::event::WindowSize;
use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::Rgb;

use crate::palette::Palette;

pub(crate) enum Question {
    Status(String),
    Color {
        index: usize,
        format: Arc<dyn Fn(Rgb) -> String + Send + Sync>,
    },
    TextArea(Arc<dyn Fn(WindowSize) -> String + Send + Sync>),
}

impl Question {
    pub(crate) fn answer(
        &self,
        palette: Option<&Palette>,
        colors: &Colors,
        size: WindowSize,
    ) -> Option<String> {
        Some(match self {
            Self::Status(text) => text.clone(),
            Self::Color { index, format } => format(palette?.report(*index, colors)),
            Self::TextArea(format) => format(size),
        })
    }
}
