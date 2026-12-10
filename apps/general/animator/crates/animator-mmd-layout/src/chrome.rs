use animator_prop::Anchor;
use rikka_app::prelude::*;
use rikka_widgets::{Flex, row};

use crate::console::{Console, Desk};
use crate::vocabulary::Section;
use crate::wording;

const FOLDED_WIDTH: f32 = 28.0;
const FOLD_GLYPH: f32 = 14.0;
const NAV_GLYPH: f32 = 16.0;
pub(crate) const LABEL_WIDTH: f32 = 22.0;

pub(crate) fn section(desk: Desk<'_>, of: Section, width: f32, body: impl View) -> Element {
    let folded = of.folds() && desk.mmd().is_folded(of);
    let content = match folded {
        true => column_of([
            fold_button(desk, of, true).any(),
            upright(wording::folded(of)).any(),
        ])
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .fill()
        .any(),
        false => {
            let mut title = vec![
                text(wording::section(of))
                    .caption()
                    .bold()
                    .no_wrap()
                    .grow(1.0)
                    .any(),
            ];
            if of.folds() {
                title.push(fold_button(desk, of, false).any());
            }
            column_of([
                row_of(title).align_items(Align::Center).fill_width().any(),
                container(body).grow(1.0).fill_width().any(),
            ])
            .gap(Space::TIGHT)
            .fill()
            .any()
        }
    };
    container(content)
        .padding(Inset::xy(6.0, 4.0))
        .background(palette().surface)
        .border(1.0, palette().outline)
        .radius(Corner::Item)
        .width(match folded {
            true => FOLDED_WIDTH,
            false => width,
        })
        .shrink(0.0)
        .fill_height()
        .clipped()
        .animated()
        .keyed(("mmd-section", of))
}

fn fold_button(desk: Desk<'_>, of: Section, folded: bool) -> Element {
    let symbol = match folded {
        true => MaterialSymbol::ADD,
        false => MaterialSymbol::REMOVE,
    };
    button(icon(symbol).extent(Length::px(FOLD_GLYPH)))
        .icon_only()
        .small()
        .ghost()
        .focusless()
        .on_press(desk.act(move |console| {
            motion::reshape();
            console.mmd_mut().fold(of, !folded);
        }))
        .tooltip(match folded {
            true => tr!("animator.mmd.tip.unfold"),
            false => tr!("animator.mmd.tip.fold"),
        })
}

fn upright(label: Label) -> impl View {
    column_of(
        label
            .to_string()
            .chars()
            .filter(|letter| !letter.is_whitespace())
            .map(|letter| text(letter.to_string()).caption().bold().any())
            .collect::<Vec<Element>>(),
    )
    .align_items(Align::Center)
}

pub(crate) fn nav(symbol: MaterialSymbol) -> Button {
    button(icon(symbol).extent(Length::px(NAV_GLYPH)))
        .icon_only()
        .small()
        .secondary()
        .focusless()
}

pub(crate) fn push(label: Label) -> Button {
    button(text(label).caption().no_wrap())
        .small()
        .secondary()
        .focusless()
}

pub(crate) fn latch(label: Label, on: bool) -> Button {
    let base = button(text(label).caption().no_wrap()).small().focusless();
    match on {
        true => base.primary(),
        false => base.secondary(),
    }
}

pub(crate) fn caption(label: Label) -> Element {
    text(label)
        .caption()
        .muted()
        .no_wrap()
        .width(LABEL_WIDTH)
        .any()
}

pub(crate) fn anchor_picker(
    desk: Desk<'_>,
    anchor: Option<&Anchor>,
    none: Label,
    enabled: bool,
    pick: impl Fn(&mut dyn Console, Option<Anchor>) + Copy + 'static,
) -> Flex {
    let figures: Vec<(String, Vec<String>)> = desk
        .cast()
        .figures()
        .iter()
        .map(|figure| {
            let bones = figure
                .skeleton
                .bones()
                .iter()
                .filter(|bone| bone.shown)
                .map(|bone| bone.name.clone())
                .collect();
            (figure.name.clone(), bones)
        })
        .collect();
    let figure_at =
        anchor.and_then(|anchor| figures.iter().position(|(name, _)| *name == anchor.figure));
    let bones = figure_at
        .map(|at| figures[at].1.clone())
        .unwrap_or_default();
    let bone_at = anchor.and_then(|anchor| bones.iter().position(|bone| *bone == anchor.bone));
    let bone_names: Vec<Label> = bones
        .iter()
        .map(|bone| Label::from(bone.as_str()))
        .collect();
    let mut models = vec![none];
    models.extend(figures.iter().map(|(name, _)| Label::from(name.as_str())));
    let figure = anchor.map(|anchor| anchor.figure.clone());
    let anchored = figure.is_some();
    row! {
        combo(Some(figure_at.map_or(0, |at| at + 1)))
            .options(models)
            .control_size(ControlSize::Small)
            .focusless()
            .enabled(enabled)
            .on_select(desk.act_with(move |console, index: usize| {
                let anchor = index
                    .checked_sub(1)
                    .and_then(|at| figures.get(at))
                    .and_then(|(figure, bones)| {
                        Some(Anchor {
                            figure: figure.clone(),
                            bone: bones.first()?.clone(),
                        })
                    });
                pick(console, anchor);
            }))
            .grow(1.0);
        combo(bone_at)
            .options(bone_names)
            .control_size(ControlSize::Small)
            .focusless()
            .enabled(anchored)
            .on_select(desk.act_with(move |console, index: usize| {
                if let (Some(figure), Some(bone)) = (&figure, bones.get(index)) {
                    pick(
                        console,
                        Some(Anchor {
                            figure: figure.clone(),
                            bone: bone.clone(),
                        }),
                    );
                }
            }))
            .grow(1.0);
    }
    .gap(Space::TIGHT)
}

pub(crate) fn frame_field(value: Option<u32>) -> NumberField {
    number_field(value.map_or(0.0, |frame| frame as f32))
        .range(0.0..=f32::from(u16::MAX) * 16.0)
        .control_size(ControlSize::Small)
}
