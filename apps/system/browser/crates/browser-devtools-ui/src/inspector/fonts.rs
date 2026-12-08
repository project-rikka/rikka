use std::sync::Arc;

use base64::Engine;
use browser_devtools::{Client, FontFace, FontPreview, LongString};
use rikka_app::prelude::*;

use crate::toolbox::Toolbox;
use crate::widgets::{code, empty, heading};

const PREVIEW_HEIGHT: f32 = 28.0;

pub(crate) async fn resolve_previews(
    client: Client,
    fonts: Vec<FontFace>,
) -> browser_devtools::Result<Vec<FontFace>> {
    let mut resolved = Vec::with_capacity(fonts.len());
    for mut font in fonts {
        if let Some(FontPreview {
            data: Some(data),
            size,
        }) = font.preview.take()
        {
            let text = data.fetch(&client).await.unwrap_or_default();
            font.preview = Some(FontPreview {
                data: Some(LongString::Short(text)),
                size,
            });
        }
        resolved.push(font);
    }
    Ok(resolved)
}

fn preview_bytes(font: &FontFace) -> Option<Arc<[u8]>> {
    let data = font.preview.as_ref()?.data.as_ref()?.initial();
    let (_, encoded) = data.split_once("base64,")?;
    base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .ok()
        .map(Arc::from)
}

fn font_card(font: &FontFace) -> Element {
    let origin = match font.uri.is_empty() {
        true => tr!("devtools.fonts.system").to_string(),
        false => font.uri.clone(),
    };
    let preview = preview_bytes(font).map(|bytes| {
        image(ImageSource::Bytes(bytes))
            .fit(ImageFit::Contain)
            .height(PREVIEW_HEIGHT)
            .fill_width()
            .any()
    });
    let axes = font.variation_axes.iter().map(|axis| {
        row_of([
            code(axis.tag.clone()).width(48.0).any(),
            text(axis.name.clone()).caption().muted().grow(1.0).any(),
            code(format!(
                "{}–{} ({})",
                axis.min_value, axis.max_value, axis.default_value
            ))
            .muted()
            .any(),
        ])
        .gap(Space::SNUG)
        .fill_width()
        .any()
    });
    container(
        column_of(
            [
                Some(text(font.name.clone()).label().semibold().any()),
                Some(code(font.css_family_name.clone()).muted().any()),
                preview,
                Some(text(origin).caption().muted().no_wrap().any()),
            ]
            .into_iter()
            .flatten()
            .chain(axes),
        )
        .gap(Space::TIGHT),
    )
    .padding(Space::SNUG)
    .border(1.0, palette().outline)
    .radius(Corner::Item)
    .fill_width()
    .any()
}

pub(crate) fn view(toolbox: &Toolbox) -> Element {
    let panel = &toolbox.inspector;
    let fonts = Arc::clone(&panel.fonts);
    let mut sections: Vec<Element> = vec![heading(tr!("devtools.fonts.used"))];
    if fonts.is_empty() {
        sections.push(empty(
            MaterialSymbol::FONT_DOWNLOAD,
            tr!("devtools.fonts.empty"),
        ));
    }
    sections.extend(fonts.iter().map(font_card));
    let all_shown = panel.all_fonts.is_some();
    sections.push(
        button(text(match all_shown {
            true => tr!("devtools.fonts.hide-all"),
            false => tr!("devtools.fonts.show-all"),
        }))
        .ghost()
        .small()
        .on_press(|toolbox: &mut Toolbox| {
            if let Some(live) = toolbox.live().cloned() {
                toolbox.inspector.load_all_fonts(&live);
            }
        })
        .any(),
    );
    if let Some(all) = panel.all_fonts.as_ref() {
        sections.extend(all.iter().map(font_card));
    }
    scrollable(
        column_of(sections)
            .gap(Space::SNUG)
            .padding(Space::SNUG)
            .fill_width(),
    )
    .fill()
    .any()
}
