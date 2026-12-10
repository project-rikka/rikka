use animator_cast::FigureId;
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::chrome::{push, section};
use crate::console::Desk;
use crate::vocabulary::{Section, Stand};

const WIDTH: f32 = 168.0;

pub(crate) fn model(desk: Desk<'_>) -> Element {
    let figures: Vec<(FigureId, String)> = desk
        .cast()
        .figures()
        .iter()
        .map(|figure| (figure.id, figure.name.clone()))
        .collect();
    let stand = desk.stand();
    let chosen = match stand {
        Stand::Camera => Some(figures.len()),
        Stand::Model => desk
            .chosen_figure_id()
            .and_then(|id| figures.iter().position(|(figure, _)| *figure == id)),
    };
    let mut options: Vec<Label> = figures
        .iter()
        .map(|(_, name)| Label::from(name.as_str()))
        .collect();
    options.push(tr!("animator.mmd.model.camera_stand"));
    let ids: Vec<FigureId> = figures.iter().map(|(id, _)| *id).collect();
    let picker = combo(chosen)
        .options(options)
        .control_size(ControlSize::Small)
        .focusless()
        .on_select(desk.act_with(move |console, index: usize| {
            console.choose_figure(ids.get(index).copied());
        }))
        .fill_width();
    let figure = stand == Stand::Model && desk.chosen_figure_id().is_some();
    let mut parts = vec![
        picker.any(),
        row! {
            push(tr!("animator.mmd.model.load"))
                .on_press(desk.act(|console| console.add_model()))
                .grow(1.0);
            push(tr!("animator.mmd.model.delete"))
                .enabled(figure)
                .on_press(desk.act(|console| console.delete_figure()))
                .grow(1.0);
        }
        .gap(Space::TIGHT)
        .fill_width()
        .any(),
    ];
    if figure {
        parts.push(switches(desk).any());
    }
    let body = column_of(parts).gap(Space::TIGHT).fill();
    section(desk, Section::Model, WIDTH, body)
}

fn switches(desk: Desk<'_>) -> impl View {
    let iks = desk.iks();
    let chosen_ik = desk
        .mmd()
        .ik
        .clone()
        .filter(|ik| iks.contains(ik))
        .or_else(|| iks.first().cloned());
    let chosen_index = chosen_ik
        .as_ref()
        .and_then(|ik| iks.iter().position(|held| held == ik));
    let ik_on = chosen_ik.as_deref().is_some_and(|ik| desk.ik_enabled(ik));
    let names = iks.clone();
    let toggled = chosen_ik.clone();
    column! {
        row! {
            checkbox(desk.figure_visible().unwrap_or(true))
                .label(text(tr!("animator.mmd.model.display")).caption().no_wrap())
                .control_size(ControlSize::Small)
                .on_toggle(desk.act_with(|console, on: bool| console.set_figure_visible(on)));
            spacer().grow(1.0);
            push(tr!("animator.mmd.model.outside"))
                .on_press(desk.act(|console| console.open_outside_parents()))
                .tooltip(tr!("animator.mmd.tip.outside"));
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .fill_width();
        row! {
            combo(chosen_index)
                .options(iks.iter().map(|ik| Label::from(ik.as_str())))
                .placeholder(tr!("animator.mmd.model.no_ik"))
                .control_size(ControlSize::Small)
                .focusless()
                .enabled(!iks.is_empty())
                .on_select(desk.act_with(move |console, index: usize| {
                    console.mmd_mut().ik = names.get(index).cloned();
                }))
                .grow(1.0);
            segmented(usize::from(!ik_on))
                .segments([tr!("animator.mmd.model.on"), tr!("animator.mmd.model.off")])
                .control_size(ControlSize::Small)
                .focusless()
                .enabled(chosen_ik.is_some())
                .on_select(desk.act_with(move |console, index: usize| {
                    if let Some(ik) = &toggled {
                        console.set_ik(ik, index == 0);
                    }
                }));
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .fill_width();
        push(tr!("animator.mmd.model.register"))
            .on_press(desk.act(|console| console.register_switches()))
            .tooltip(tr!("animator.mmd.tip.register_switches"))
            .fill_width();
    }
    .gap(Space::TIGHT)
    .fill_width()
}
