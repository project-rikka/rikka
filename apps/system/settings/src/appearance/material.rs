use std::ops::RangeInclusive;
use std::rc::Rc;

use rikka_app::prelude::*;
use rikka_settings::session::appearance;
use rikka_theme::{MaterialStyle, MaterialYou, Palette, Theme, Variant};
use rikka_widgets::{column, row};

use crate::amount::amount;
use crate::appearance::component::Appearance;
use crate::appearance::themes::{PREVIEW_BORDER, PREVIEW_BORDER_ALPHA};
use crate::domain::DomainPage;

const STYLE_WIDTH: f32 = 104.0;
const SWATCH: f32 = 40.0;

const CONTRAST: RangeInclusive<f32> = -1.0..=1.0;
const CONTRAST_STEP: f32 = 0.1;

pub(super) fn material(
    appearance: &Appearance,
    material: MaterialYou,
    variant: Variant,
) -> impl View {
    let contrast = appearance.number(
        appearance::MATERIAL_CONTRAST,
        appearance::MATERIAL_CONTRAST_DEFAULT,
    );
    column! {
        text(tr!("settings.appearance.material.style")).label().muted();
        styles(style(appearance), material, variant);
        field(
            tr!("settings.appearance.material.contrast"),
            amount(
                contrast,
                CONTRAST,
                CONTRAST_STEP,
                format!("{:.0}%", contrast * 100.0),
                |appearance: &mut Appearance, contrast: f32| {
                    appearance
                        .domain_mut()
                        .set(appearance::MATERIAL_CONTRAST, f64::from(contrast));
                },
            ),
        );
    }
    .gap(Space::SNUG)
    .fill_width()
}

fn styles(chosen: MaterialStyle, material: MaterialYou, variant: Variant) -> impl View {
    let swatches: Rc<[Palette]> = MaterialStyle::ALL
        .iter()
        .map(|style| Theme::from_spec(&material.style(*style).spec(variant)).opaque_palette())
        .collect();
    lazy_tiles(
        Length::px(STYLE_WIDTH),
        MaterialStyle::ALL.len(),
        move |slot| {
            style_tile(
                MaterialStyle::ALL[slot.index],
                swatches[slot.index],
                slot.selected,
            )
        },
    )
    .selected(MaterialStyle::ALL.iter().position(|style| *style == chosen))
    .lit(true)
    .gap(Space::SNUG)
    .on_select(|appearance: &mut Appearance, at: usize| {
        if let Some(style) = MaterialStyle::ALL.get(at) {
            appearance
                .domain_mut()
                .set(appearance::MATERIAL_STYLE, style.slug());
        }
    })
    .fill_width()
}

fn style_tile(style: MaterialStyle, colors: Palette, selected: bool) -> impl View {
    column! {
        swatch(colors);
        text(Label::translated(&format!(
            "settings.appearance.material.{}",
            style.slug()
        )))
        .caption()
        .no_wrap()
        .color(palette().ink(selected));
    }
    .gap(Space::TIGHT)
    .padding(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
}

fn swatch(colors: Palette) -> impl View {
    let half = SWATCH / 2.0;
    container(column! {
        part(colors.accent, SWATCH, half);
        row! {
            part(colors.text_muted, half, half);
            part(colors.background, half, half);
        };
    })
    .radius(half)
    .border(
        PREVIEW_BORDER,
        colors.outline.with_alpha(PREVIEW_BORDER_ALPHA),
    )
    .clip_content()
    .width(SWATCH)
    .height(SWATCH)
}

fn part(color: Color, width: f32, height: f32) -> impl View {
    container(spacer())
        .background(color)
        .width(width)
        .height(height)
}

fn style(appearance: &Appearance) -> MaterialStyle {
    appearance
        .domain()
        .non_empty_string(appearance::MATERIAL_STYLE)
        .and_then(|slug| MaterialStyle::from_slug(&slug))
        .unwrap_or_default()
}
