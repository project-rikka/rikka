use rikka_file_kind::Media;
use rikka_format::format_bytes;
use rikka_ui::{
    Color, Element, IntoHandler, Label, Length, MaterialSymbol, Text, TextStyled, View, motion,
    palette, text,
};
use rikka_widgets::{button, icon};

const GLYPH: f32 = 18.0;

/// A file's format, size in pixels when it has one, and size on disk, in one line.
#[must_use]
pub fn description(media: Media) -> Element {
    let facts = facts(media);
    motion::roll(facts.clone(), readout(facts, palette().text_muted))
}

fn facts(media: Media) -> String {
    let name = media.format.name();
    let size = format_bytes(media.bytes);
    match media.extent {
        Some(extent) => format!("{name} · {}×{} · {size}", extent.width, extent.height),
        None => format!("{name} · {size}"),
    }
}

/// A fact in a status row.
pub fn readout(label: impl Into<Label>, color: Color) -> Text {
    text(label).caption().color(color).no_wrap()
}

/// An icon button in a status row.
pub fn tool<Marker>(
    symbol: MaterialSymbol,
    press: impl IntoHandler<(), (), Marker>,
    enabled: bool,
) -> impl View {
    button(icon(symbol).extent(Length::px(GLYPH)))
        .icon_only()
        .small()
        .enabled(enabled)
        .on_press(press)
}
