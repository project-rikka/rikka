use std::rc::Rc;

use rikka_app::prelude::*;
use rikka_theme::{MaterialYou, Palette, Theme, ThemeRegistry, ThemeSpec, Variant};
use rikka_widgets::{column, row};

use crate::appearance::component::Appearance;

const TILE_WIDTH: f32 = 176.0;
const PREVIEW_HEIGHT: f32 = 92.0;
pub(super) const PREVIEW_BORDER: f32 = 1.0;
pub(super) const PREVIEW_BORDER_ALPHA: f32 = 0.35;
const WINDOW_WIDTH: f32 = 112.0;
const LINE_HEIGHT: f32 = 6.0;
const TITLE_LINE_WIDTH: f32 = 64.0;
const BODY_LINE_WIDTH: f32 = 44.0;
const PILL_WIDTH: f32 = 34.0;
const PILL_HEIGHT: f32 = 12.0;

const VARIANTS: [Variant; 2] = [Variant::Light, Variant::Dark];

pub(super) struct Installed {
    slug: String,
    name: String,
    family: Family,
    variant: Variant,
    palette: Palette,
}

impl Installed {
    pub(super) fn slug(&self) -> &str {
        &self.slug
    }

    pub(super) fn variant(&self) -> Variant {
        self.variant
    }

    pub(super) fn is_material(&self) -> bool {
        self.family == Family::Material
    }

    fn preview(&self, material: MaterialYou) -> Palette {
        match self.family {
            Family::Material => Theme::from_spec(&material.spec(self.variant)).opaque_palette(),
            Family::Rikka | Family::Installed => self.palette,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Family {
    Rikka,
    Installed,
    Material,
}

impl Family {
    fn from_spec(spec: &ThemeSpec) -> Self {
        match spec.slug.as_str() {
            Theme::LIGHT_SLUG | Theme::DARK_SLUG => Self::Rikka,
            MaterialYou::DARK_SLUG | MaterialYou::LIGHT_SLUG => Self::Material,
            _ => Self::Installed,
        }
    }
}

pub(super) fn installed(registry: Option<&ThemeRegistry>) -> Vec<Installed> {
    let mut themes: Vec<Installed> = registry
        .into_iter()
        .flat_map(ThemeRegistry::iter)
        .map(|spec| Installed {
            slug: spec.slug.clone(),
            name: spec.name.clone(),
            family: Family::from_spec(spec),
            variant: spec.variant,
            palette: Theme::from_spec(spec).opaque_palette(),
        })
        .collect();
    themes.sort_by_cached_key(|theme| (theme.family, theme.name.to_lowercase()));
    themes
}

struct Tile {
    index: usize,
    name: String,
    palette: Palette,
}

pub(super) fn gallery(
    themes: &[Installed],
    worn: Option<usize>,
    shown: Variant,
    material: MaterialYou,
) -> impl View {
    let at = VARIANTS
        .iter()
        .position(|variant| *variant == shown)
        .unwrap_or_default();
    column! {
        segmented(at)
            .segments(VARIANTS.map(label))
            .on_select(|appearance: &mut Appearance, at: usize| {
                if let Some(variant) = VARIANTS.get(at) {
                    appearance.show(*variant);
                }
            })
            .fill_width();
        page_stack(at, column! { grid(themes, worn, shown, material); }.fill_width())
            .fill_width();
    }
    .gap(Space::NORMAL)
    .fill_width()
}

fn label(variant: Variant) -> Label {
    match variant {
        Variant::Light => tr!("settings.appearance.variants.light"),
        Variant::Dark => tr!("settings.appearance.variants.dark"),
    }
}

fn grid(
    themes: &[Installed],
    worn: Option<usize>,
    shown: Variant,
    material: MaterialYou,
) -> impl View {
    let tiles: Rc<[Tile]> = themes
        .iter()
        .enumerate()
        .filter(|(_, theme)| theme.variant == shown)
        .map(|(index, theme)| Tile {
            index,
            name: theme.name.clone(),
            palette: theme.preview(material),
        })
        .collect();
    let selected = tiles.iter().position(|tile| Some(tile.index) == worn);
    let drawn = Rc::clone(&tiles);
    lazy_tiles(Length::px(TILE_WIDTH), tiles.len(), move |slot| {
        tile(&drawn[slot.index], slot.selected)
    })
    .selected(selected)
    .lit(true)
    .gap(Space::SNUG)
    .on_select(move |appearance: &mut Appearance, at: usize| {
        if let Some(tile) = tiles.get(at) {
            appearance.wear(tile.index);
        }
    })
    .fill_width()
}

fn tile(tile: &Tile, selected: bool) -> impl View + use<> {
    column! {
        preview(tile.palette);
        text(tile.name.as_str())
            .label()
            .no_wrap()
            .color(palette().ink(selected));
    }
    .gap(Space::SNUG)
    .padding(Space::SNUG)
    .fill_width()
}

fn preview(colors: Palette) -> impl View {
    container(window(colors))
        .background(colors.background)
        .border(
            PREVIEW_BORDER,
            colors.outline.with_alpha(PREVIEW_BORDER_ALPHA),
        )
        .radius(Corner::Item.nested(Space::SNUG.px()))
        .center()
        .fill_width()
        .height(PREVIEW_HEIGHT)
}

fn window(colors: Palette) -> impl View {
    container(
        column! {
            line(colors.text, TITLE_LINE_WIDTH);
            line(colors.text_muted, BODY_LINE_WIDTH);
            row! {
                pill(colors.accent);
                pill(colors.surface_variant);
            }
            .gap(Space::TIGHT);
        }
        .gap(Space::TIGHT),
    )
    .background(colors.surface)
    .radius(Corner::Item)
    .padding(Space::SNUG)
    .width(WINDOW_WIDTH)
}

fn line(color: Color, width: f32) -> impl View {
    container(spacer())
        .background(color)
        .radius(LINE_HEIGHT / 2.0)
        .width(width)
        .height(LINE_HEIGHT)
}

fn pill(color: Color) -> impl View {
    container(spacer())
        .background(color)
        .radius(PILL_HEIGHT / 2.0)
        .width(PILL_WIDTH)
        .height(PILL_HEIGHT)
}
