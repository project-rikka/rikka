use animator_cast::{Cast, Prop, PropId, Subject, SurfacePurpose};
use animator_garment::{Drape, Grip, Origin};
use animator_prop::{Holder, PropKind};
use animator_ui::{glyph_menu, labelled};
use animator_wardrobe::{Part, Slot};
use rikka_app::prelude::*;
use rikka_widgets::row;

use crate::garment_editing::TakeOff;
use crate::{Desk, Reach};

struct Place {
    id: PropId,
    name: String,
}

fn places(cast: &Cast, except: Option<PropId>) -> Vec<Place> {
    cast.items_of(PropKind::Accessory)
        .filter(|track| track.prop.garment_source().is_none() && Some(track.prop.id) != except)
        .map(|track| Place {
            id: track.prop.id,
            name: track.prop.name.clone(),
        })
        .collect()
}

fn nowhere() -> MenuItem {
    menu_item(tr!("animator.garment.no_items")).enabled(false)
}

pub(super) fn take_off_menu(
    desk: Desk<'_>,
    subject: Subject,
    part: &Part<'_>,
    worn: bool,
) -> Option<Element> {
    let Subject::Figure(figure) = subject else {
        return None;
    };
    if part.slot == Slot::Body {
        return None;
    }
    let slot = part.slot;
    let names: Vec<String> = part.names().map(str::to_owned).collect();
    let places = places(desk.cast(), None);
    let reach = desk.reach();
    let menu = glyph_menu(MaterialSymbol::CHECKROOM, move || {
        let choose = |how: TakeOff, origin: Origin, label: Label| {
            let names = names.clone();
            menu_item(label).enabled(worn).on_press(
                reach.act(move |studio| studio.take_off(figure, &names, slot, how, origin)),
            )
        };
        let set = |origin: Origin| {
            let hang: Vec<MenuItem> = match places.is_empty() {
                true => vec![nowhere()],
                false => places
                    .iter()
                    .map(|place| {
                        choose(
                            TakeOff::HangOn(place.id),
                            origin,
                            Label::from(place.name.clone()),
                        )
                    })
                    .collect(),
            };
            let lay: Vec<MenuItem> = places
                .iter()
                .map(|place| {
                    choose(
                        TakeOff::LayOn(place.id),
                        origin,
                        Label::from(place.name.clone()),
                    )
                })
                .chain(places.first().map(|_| menu_separator()))
                .chain([choose(
                    TakeOff::LayOnFloor,
                    origin,
                    tr!("animator.garment.floor"),
                )])
                .collect();
            [
                menu_item(tr!("animator.garment.hang_on"))
                    .enabled(worn)
                    .items(hang),
                menu_item(tr!("animator.garment.lay_on"))
                    .enabled(worn)
                    .items(lay),
                choose(TakeOff::Drop, origin, tr!("animator.garment.drop")),
            ]
        };
        let mut items = vec![menu_header(tr!("animator.garment.take_off"))];
        items.extend(set(Origin::TakenOff));
        items.push(menu_separator());
        items.push(menu_header(tr!("animator.garment.place_copy")));
        items.extend(set(Origin::Copied));
        items
    })
    .ghost()
    .any()
    .tooltip(tr!("animator.garment.take_off"));
    Some(menu)
}

pub(super) fn rows(desk: Desk<'_>, prop: &Prop) -> Vec<Element> {
    let Some(garment) = prop.garment_source() else {
        return Vec::new();
    };
    let id = prop.id;
    let settling = desk.is_settling(id);
    let mode = match garment.drape {
        Drape::Hang(_) => tr!("animator.garment.mode.hang"),
        Drape::Lay => tr!("animator.garment.mode.lay"),
        Drape::Drop => tr!("animator.garment.mode.drop"),
    };
    let state = match settling {
        true => tr!("animator.garment.settling"),
        false => mode,
    };
    let title = match garment.origin {
        Origin::TakenOff => tr!("animator.garment.title"),
        Origin::Copied => tr!("animator.garment.copy_title"),
    };
    let mut rows = vec![labelled(
        title,
        motion::swap(settling, text(state).no_wrap().muted()),
        None,
    )];
    let frame = desk.transport().frame() as f32;
    let hung_on_item = matches!(prop.motion.anchor_at(frame), Some(Holder::Item(_)));
    if let Drape::Hang(grip) = garment.drape {
        rows.push(motion::unfold("garment-grip", grip_row(desk, id, grip)));
        if hung_on_item {
            let picking = desk.picking_surface() == Some(SurfacePurpose::HangPoint(id));
            rows.push(motion::unfold(
                "garment-hang-point",
                hang_point_row(desk.reach(), id, garment.hang.is_some(), picking),
            ));
        }
    }
    let places = places(desk.cast(), None);
    let laying = desk.picking_surface() == Some(SurfacePurpose::Lay(id));
    rows.push(moves(desk.reach(), id, places, laying));
    rows.push(actions(
        desk.reach(),
        id,
        settling,
        garment.origin,
        desk.wearer_of(id).is_some(),
    ));
    rows
}

fn grip_row(desk: Desk<'_>, id: PropId, grip: Grip) -> Element {
    labelled(
        tr!("animator.garment.grip"),
        number_field(grip.width)
            .range(Grip::WIDTHS)
            .step(0.01)
            .decimals(2)
            .control_size(ControlSize::Small)
            .on_commit(desk.act_with(move |studio, width: f32| {
                studio.grip_garment(id, Grip { width, ..grip });
            }))
            .fill_width(),
        None,
    )
}

fn hang_point_row(reach: Reach, id: PropId, set: bool, picking: bool) -> Element {
    let state = match set {
        true => tr!("animator.garment.hang_point_set"),
        false => tr!("animator.garment.hang_point_auto"),
    };
    let choose = match picking {
        true => button(text(tr!("animator.garment.cancel")).caption().no_wrap())
            .small()
            .focusless()
            .secondary()
            .on_press(reach.act(|studio| studio.cancel_surface_pick())),
        false => button(
            text(tr!("animator.garment.set_hang_point"))
                .caption()
                .no_wrap(),
        )
        .small()
        .focusless()
        .on_press(reach.act(move |studio| {
            studio.pick_surface(SurfacePurpose::HangPoint(id));
        })),
    };
    let reset = button(text(tr!("animator.garment.automatic")).caption().no_wrap())
        .small()
        .focusless()
        .ghost()
        .enabled(set)
        .on_press(reach.act(move |studio| studio.reset_hang_point(id)));
    labelled(
        tr!("animator.garment.hang_point"),
        row! {
            container(motion::swap(set, text(state).caption().no_wrap().muted())).grow(1.0);
            motion::swap(("hang-point-pick", picking), choose);
            reset;
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .fill_width(),
        None,
    )
}

fn moves(reach: Reach, id: PropId, places: Vec<Place>, laying: bool) -> Element {
    let hang = menu_button(
        text(tr!("animator.garment.hang_on")).caption(),
        move || match places.is_empty() {
            true => vec![nowhere()],
            false => places
                .iter()
                .map(|place| {
                    let on = place.id;
                    menu_item(Label::from(place.name.clone()))
                        .on_press(reach.act(move |studio| studio.hang_garment(id, on)))
                })
                .collect(),
        },
    )
    .small()
    .focusless()
    .fill_width();
    let lay = match laying {
        true => button(text(tr!("animator.garment.cancel")).caption().no_wrap())
            .small()
            .focusless()
            .secondary()
            .on_press(reach.act(|studio| studio.cancel_surface_pick())),
        false => button(text(tr!("animator.garment.lay_here")).caption().no_wrap())
            .small()
            .focusless()
            .on_press(reach.act(move |studio| studio.pick_surface(SurfacePurpose::Lay(id)))),
    };
    row! {
        container(hang).grow(1.0);
        container(motion::swap(("garment-lay", laying), lay.fill_width())).grow(1.0);
    }
    .gap(Space::TIGHT)
    .fill_width()
    .any()
}

fn actions(reach: Reach, id: PropId, settling: bool, origin: Origin, worn_by: bool) -> Element {
    let settle = button(text(tr!("animator.garment.settle")))
        .small()
        .focusless()
        .enabled(!settling)
        .on_press(reach.act(move |studio| studio.settle_garment(id)));
    let mut parts = vec![settle.any()];
    if origin == Origin::TakenOff {
        let back = menu_button(text(tr!("animator.garment.put_back")), move || {
            vec![
                menu_item(tr!("animator.garment.put_back"))
                    .on_press(reach.act(move |studio| studio.put_back_on(id, false))),
                menu_item(tr!("animator.garment.put_back_keep"))
                    .on_press(reach.act(move |studio| studio.put_back_on(id, true))),
            ]
        })
        .small()
        .focusless()
        .enabled(worn_by);
        parts.push(back.any());
    }
    row_of(parts).gap(Space::TIGHT).fill_width().any()
}
