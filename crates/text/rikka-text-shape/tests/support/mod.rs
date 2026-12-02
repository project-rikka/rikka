use std::str::FromStr;

use rikka_text_font::FontFile;
use rikka_text_shape::{
    Buffer, BufferFlags, Direction, Features, Language, SegmentProperties, ShapeFace,
};
use rikka_text_unicode::Script;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Shaped {
    pub(crate) glyph: u16,
    pub(crate) cluster: u32,
    pub(crate) x_advance: i32,
    pub(crate) x_offset: i32,
    pub(crate) y_offset: i32,
    pub(crate) unsafe_to_break: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Request<'a> {
    pub(crate) script: Option<Script>,
    pub(crate) direction: Option<Direction>,
    pub(crate) language: Option<&'a str>,
    pub(crate) features: &'a str,
    pub(crate) flags: BufferFlags,
    pub(crate) face: u32,
    pub(crate) variations: &'a [(&'a [u8; 4], f32)],
}

pub(crate) fn shape_with(data: &'static [u8], text: &str, request: &Request<'_>) -> Vec<Shaped> {
    let file = FontFile::new(data).expect("failed to parse font");
    let font = file.face(request.face).expect("missing face");
    let location = font.location(
        request
            .variations
            .iter()
            .map(|(tag, value)| (rikka_text_font::Tag::new(tag), *value)),
    );
    let face = ShapeFace::new(font, location);
    let mut buffer = Buffer::new();
    buffer.push_str(text, 0);
    buffer.set_flags(request.flags);
    let mut properties = match request.script {
        Some(script) => SegmentProperties::new(script),
        None => buffer.guess_properties(),
    };
    if let Some(direction) = request.direction {
        properties.direction = direction;
    }
    properties.language = request
        .language
        .map(|language| Language::from_str(language).expect("invalid language"));
    let features = Features::from_str(request.features).expect("invalid features");
    face.plan(&properties, &features).shape(&mut buffer);
    buffer
        .glyph_infos()
        .iter()
        .zip(buffer.glyph_positions())
        .map(|(info, position)| Shaped {
            glyph: info.glyph().0,
            cluster: info.cluster(),
            x_advance: position.x_advance,
            x_offset: position.x_offset,
            y_offset: position.y_offset,
            unsafe_to_break: info.unsafe_to_break(),
        })
        .collect()
}

pub(crate) fn shape_text(data: &'static [u8], text: &str) -> Vec<Shaped> {
    shape_with(data, text, &Request::default())
}

pub(crate) fn glyphs(shaped: &[Shaped]) -> Vec<u16> {
    shaped.iter().map(|glyph| glyph.glyph).collect()
}

pub(crate) fn nominal_glyph(data: &[u8], codepoint: u32) -> u16 {
    let file = FontFile::new(data).expect("failed to parse font");
    let font = file.face(0).expect("missing face");
    font.charmap()
        .and_then(|charmap| charmap.map(codepoint))
        .map(|glyph| glyph.0)
        .expect("codepoint is not mapped")
}
