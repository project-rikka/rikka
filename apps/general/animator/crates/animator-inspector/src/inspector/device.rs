use animator_body::Side;
use animator_cast::{Prop, PropRole, SurfacePurpose};
use animator_prop::PropKind;
use animator_screen::SurfaceRole;
use animator_ui::{labelled, screen_picks};
use rikka_app::prelude::*;

use crate::{Desk, Reach, SurfaceSuggestion};

const CHIP_GLYPH: f32 = 14.0;

pub(super) fn device(desk: Desk<'_>, role: PropRole, prop: &Prop) -> Option<Element> {
    let PropRole::Item(item) = role else {
        return None;
    };
    if prop.kind != PropKind::Accessory || prop.garment_source().is_some() {
        return None;
    }
    let picking = desk.picking_surface();
    let suggestions = desk.surface_suggestions(role);
    let mut parts = vec![screen_row(
        desk,
        role,
        picking == Some(SurfacePurpose::Screen(item)),
    )];
    parts.extend(chips(
        desk.reach(),
        role,
        &suggestions,
        SurfaceRole::Screen,
        "screen-chips",
    ));
    parts.push(lens_row(
        desk.reach(),
        item,
        picking == Some(SurfacePurpose::Lens(item)),
    ));
    parts.extend(chips(
        desk.reach(),
        role,
        &suggestions,
        SurfaceRole::Lens,
        "lens-chips",
    ));
    parts.push(hold_row(desk, role));
    Some(column_of(parts).gap(Space::TIGHT).fill_width().any())
}

fn cancel(reach: Reach) -> Element {
    button(text(tr!("animator.device.cancel")).caption().no_wrap())
        .small()
        .focusless()
        .secondary()
        .on_press(reach.act(|studio| studio.cancel_surface_pick()))
        .fill_width()
        .any()
}

fn screen_row(desk: Desk<'_>, role: PropRole, picking: bool) -> Element {
    let reach = desk.reach();
    let control = match picking {
        true => cancel(reach),
        false => {
            let cameras = desk.camera_names();
            let held = desk.held_camera(role);
            menu_button(
                text(tr!("animator.device.choose_screen")).caption(),
                move || {
                    let choose = |label: Label, pick: animator_ui::ScreenPick| {
                        menu_item(label).on_press(reach.act(move |studio| {
                            studio.choose_screen_surface(role, pick.clone());
                        }))
                    };
                    let mut items = Vec::new();
                    if let Some(held) = &held {
                        items.push(choose(
                            tr!("animator.device.own_camera", camera = held.as_str()),
                            animator_ui::ScreenPick::Camera(held.clone()),
                        ));
                        items.push(menu_separator());
                    }
                    items.extend(screen_picks(&cameras, choose));
                    items
                },
            )
            .small()
            .focusless()
            .fill_width()
            .any()
        }
    };
    labelled(
        tr!("animator.device.screen"),
        motion::swap(("screen-surface", picking), control),
        None,
    )
}

fn lens_row(reach: Reach, item: animator_cast::PropId, picking: bool) -> Element {
    let control = match picking {
        true => cancel(reach),
        false => button(text(tr!("animator.device.add_camera")).caption().no_wrap())
            .small()
            .focusless()
            .on_press(reach.act(move |studio| studio.pick_surface(SurfacePurpose::Lens(item))))
            .fill_width()
            .any(),
    };
    labelled(
        tr!("animator.device.lens"),
        motion::swap(("lens-surface", picking), control),
        None,
    )
}

fn chips(
    reach: Reach,
    role: PropRole,
    suggestions: &[SurfaceSuggestion],
    wanted: SurfaceRole,
    key: &'static str,
) -> Option<Element> {
    let symbol = match wanted {
        SurfaceRole::Screen => MaterialSymbol::DEVICES,
        SurfaceRole::Lens => MaterialSymbol::PHOTO_CAMERA,
    };
    let chips: Vec<Element> = suggestions
        .iter()
        .filter(|suggestion| suggestion.role == wanted)
        .map(|suggestion| {
            let chosen = suggestion.clone();
            let face = row_of([
                icon(symbol).extent(Length::px(CHIP_GLYPH)).any(),
                text(Label::from(suggestion.name.as_str()))
                    .caption()
                    .no_wrap()
                    .any(),
            ])
            .gap(Space::TIGHT)
            .align_items(Align::Center);
            let chip = button(face)
                .small()
                .focusless()
                .secondary()
                .on_press(reach.act(move |studio| studio.use_suggestion(role, &chosen)))
                .tooltip(match wanted {
                    SurfaceRole::Screen => tr!("animator.device.use_screen"),
                    SurfaceRole::Lens => tr!("animator.device.use_lens"),
                });
            motion::mark((key, suggestion.material), chip)
        })
        .collect();
    if chips.is_empty() {
        return None;
    }
    Some(motion::unfold(
        key,
        row_of(chips).gap(Space::TIGHT).wrap_items().fill_width(),
    ))
}

fn hold_row(desk: Desk<'_>, role: PropRole) -> Element {
    let figures: Vec<(animator_cast::FigureId, String)> = desk
        .cast()
        .figures()
        .iter()
        .filter(|figure| figure.body.is_some())
        .map(|figure| (figure.id, figure.name.clone()))
        .collect();
    let reach = desk.reach();
    let enabled = !figures.is_empty();
    let menu = menu_button(
        text(tr!("animator.device.hold_in_hand")).caption(),
        move || {
            let hands = |figure: animator_cast::FigureId| {
                [Side::Right, Side::Left].map(|side| {
                    menu_item(animator_ui::holding_hand_label(side))
                        .on_press(reach.act(move |studio| studio.hold_in_hand(role, figure, side)))
                })
            };
            match figures.as_slice() {
                [(figure, _)] => hands(*figure).into(),
                many => many
                    .iter()
                    .map(|(figure, name)| {
                        menu_item(Label::from(name.as_str()))
                            .submenu(true)
                            .items(hands(*figure).to_vec())
                    })
                    .collect(),
            }
        },
    )
    .small()
    .focusless()
    .enabled(enabled)
    .fill_width();
    labelled(tr!("animator.device.hold"), menu, None)
}
