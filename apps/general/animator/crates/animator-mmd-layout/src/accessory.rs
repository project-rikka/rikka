use animator_cast::PropRole;
use animator_prop::{Anchor, Holder};
use rikka_app::prelude::*;
use rikka_widgets::row;

use crate::chrome::{push, section};
use crate::console::Desk;
use crate::vocabulary::{Placing, Section};

const WIDTH: f32 = 252.0;
const NAME_WIDTH: f32 = 18.0;

pub(crate) fn accessory(desk: Desk<'_>) -> Element {
    let accessories = desk.accessories();
    let chosen = desk.chosen_accessory();
    let index = chosen.and_then(|role| accessories.iter().position(|(held, _)| *held == role));
    let roles: Vec<PropRole> = accessories.iter().map(|(role, _)| *role).collect();
    let mut parts = vec![
        row! {
            combo(index)
                .options(accessories.iter().map(|(_, name)| Label::from(name.as_str())))
                .placeholder(tr!("animator.mmd.accessory.none"))
                .control_size(ControlSize::Small)
                .focusless()
                .on_select(desk.act_with(move |console, at: usize| {
                    if let Some(role) = roles.get(at) {
                        console.choose_accessory(*role);
                    }
                }))
                .grow(1.0);
            push(tr!("animator.mmd.accessory.load"))
                .on_press(desk.act(|console| console.add_accessory()));
            push(tr!("animator.mmd.accessory.delete"))
                .enabled(chosen.is_some())
                .on_press(desk.act(|console| console.delete_accessory()));
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .fill_width()
        .any(),
    ];
    if let Some(role) = chosen {
        parts.push(attachment(desk, role).any());
        parts.push(placements(desk, role).any());
        parts.push(
            push(tr!("animator.mmd.accessory.register"))
                .on_press(desk.act(|console| console.register_accessory()))
                .fill_width()
                .any(),
        );
    }
    let body = column_of(parts).gap(Space::TIGHT).fill();
    section(desk, Section::Accessory, WIDTH, body)
}

struct Offer {
    holder: Option<Holder>,
    label: Label,
    parts: Vec<(Holder, Label)>,
}

fn offers(desk: Desk<'_>, role: PropRole) -> Vec<Offer> {
    let cast = desk.cast();
    let figures = cast.figures().iter().map(|figure| {
        let parts: Vec<(Holder, Label)> = figure
            .skeleton
            .bones()
            .iter()
            .filter(|bone| bone.shown)
            .map(|bone| {
                let holder = Holder::Figure(Anchor {
                    figure: figure.name.clone(),
                    bone: bone.name.clone(),
                });
                (holder, Label::from(bone.name.as_str()))
            })
            .collect();
        Offer {
            holder: parts.first().map(|(holder, _)| holder.clone()),
            label: Label::from(figure.name.as_str()),
            parts,
        }
    });
    let items = cast
        .items()
        .iter()
        .filter(|track| track.prop.role() != role)
        .map(|track| {
            let name = track.prop.name.clone();
            let whole = Holder::item(name.clone(), None);
            let bones = track.prop.bone_names().map(|bone| {
                (
                    Holder::item(name.clone(), Some(bone.to_owned())),
                    Label::from(bone),
                )
            });
            Offer {
                holder: Some(whole.clone()),
                label: tr!("animator.mmd.accessory.item", name = name.as_str()),
                parts: std::iter::once((whole, tr!("animator.mmd.accessory.whole_item")))
                    .chain(bones)
                    .collect(),
            }
        });
    std::iter::once(Offer {
        holder: None,
        label: tr!("animator.mmd.accessory.ground"),
        parts: Vec::new(),
    })
    .chain(figures)
    .chain(items)
    .collect()
}

fn same_holder(offer: &Offer, held: Option<&Holder>) -> bool {
    match (&offer.holder, held) {
        (None, None) => true,
        (Some(Holder::Figure(one)), Some(Holder::Figure(two))) => one.figure == two.figure,
        (Some(Holder::Item(one)), Some(Holder::Item(two))) => one.item == two.item,
        _ => false,
    }
}

fn holder_picker(desk: Desk<'_>, role: PropRole, held: Option<&Holder>, enabled: bool) -> Flex {
    let offers = offers(desk, role);
    let chosen = offers.iter().position(|offer| same_holder(offer, held));
    let parts: Vec<(Holder, Label)> = chosen.map_or_else(Vec::new, |at| offers[at].parts.clone());
    let part_at = held.and_then(|held| parts.iter().position(|(holder, _)| holder == held));
    let labels: Vec<Label> = offers.iter().map(|offer| offer.label.clone()).collect();
    let holders: Vec<Option<Holder>> = offers.into_iter().map(|offer| offer.holder).collect();
    let part_labels: Vec<Label> = parts.iter().map(|(_, label)| label.clone()).collect();
    let has_parts = !parts.is_empty();
    row! {
        combo(chosen)
            .options(labels)
            .control_size(ControlSize::Small)
            .focusless()
            .enabled(enabled)
            .on_select(desk.act_with(move |console, index: usize| {
                if let Some(holder) = holders.get(index) {
                    console.attach_prop(role, holder.clone());
                }
            }))
            .grow(1.0);
        combo(part_at)
            .options(part_labels)
            .control_size(ControlSize::Small)
            .focusless()
            .enabled(enabled && has_parts)
            .on_select(desk.act_with(move |console, index: usize| {
                if let Some((holder, _)) = parts.get(index) {
                    console.attach_prop(role, Some(holder.clone()));
                }
            }))
            .grow(1.0);
    }
    .gap(Space::TIGHT)
}

fn attachment(desk: Desk<'_>, role: PropRole) -> impl View {
    let frame = desk.transport().frame();
    let held = desk
        .prop_of(role)
        .and_then(|prop| prop.motion.anchor_at(frame as f32).cloned());
    let attaches = desk.prop_of(role).is_some_and(|prop| prop.kind.attaches());
    row! {
        checkbox(desk.accessory_visible(role))
            .label(text(tr!("animator.mmd.accessory.display")).caption().no_wrap())
            .control_size(ControlSize::Small)
            .on_toggle(desk.act_with(move |console, on: bool| {
                console.set_accessory_visible(role, on);
            }));
        holder_picker(desk, role, held.as_ref(), attaches).grow(1.0);
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .fill_width()
}

fn placements(desk: Desk<'_>, role: PropRole) -> impl View {
    let placement = desk.placement(role);
    let rows: Vec<Element> = Placing::ROWS
        .iter()
        .map(|placings| {
            let cells: Vec<Element> = placings
                .iter()
                .map(|placing| {
                    let placing = *placing;
                    row! {
                        text(placing.label())
                            .caption()
                            .muted()
                            .no_wrap()
                            .width(NAME_WIDTH);
                        number_field(placement.map_or(0.0, |placement| placement.get(placing)))
                            .step(match placing.decimals() {
                                1 => 1.0,
                                _ => 0.1,
                            })
                            .decimals(placing.decimals())
                            .control_size(ControlSize::Small)
                            .on_commit(desk.act_with(move |console, value: f32| {
                                console.set_placing(role, placing, value);
                            }))
                            .grow(1.0);
                    }
                    .gap(Space::NONE)
                    .align_items(Align::Center)
                    .grow(1.0)
                    .any()
                })
                .collect();
            row_of(cells).gap(Space::TIGHT).fill_width().any()
        })
        .collect();
    column_of(rows).gap(Space::TIGHT).fill_width()
}
