use animator_cast::PropRole;
use rikka_app::prelude::*;
use rikka_widgets::row;

use crate::chrome::{anchor_picker, push, section};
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

fn attachment(desk: Desk<'_>, role: PropRole) -> impl View {
    let frame = desk.transport().frame();
    let anchor = desk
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
        anchor_picker(
            desk,
            anchor.as_ref(),
            tr!("animator.mmd.accessory.ground"),
            attaches,
            move |console, anchor| console.attach_prop(role, anchor),
        )
        .grow(1.0);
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
