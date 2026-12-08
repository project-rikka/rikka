use animate_inspector::HoldEditing;
use animate_inspector::{CARDS_CORNER, Desk, Reach, cards, inspector};
use animate_stage::Blowing;
use animate_viewport::{Gesture, Screen};
use rikka_app::prelude::*;
use rikka_ui::{Accept, DragAction, DragOffer};
use rikka_widgets::row;

use crate::animate::{Animate, shelving, studio};
use crate::command::Command;
use crate::dialogs;
use crate::dock::{dock, shader_desk, sound_desk};

const URI_LIST: &str = "text/uri-list";
const INSPECTOR: &str = "animate.inspector";

pub(crate) fn view(animate: &Animate) -> impl View {
    let ratio = animate.split().clone();
    let workspace = split(
        Axis::Vertical,
        animate.split().first(),
        stage(animate),
        dock(animate),
    )
    .on_resize(move |share: f32| {
        ratio.set(share);
        skip_view();
    })
    .fill();
    let body = row! {
        animate_library_browser::library(animate_library_browser::Desk::new(
            animate,
            animate_library_browser::Reach::new(shelving),
        ));
        rule_upright();
        container(workspace).grow(1.0).fill_height();
        if animate.is_inspector_open() {
            row! {
                rule_upright();
                inspector(
                    Desk::new(animate, Reach::new(studio)),
                    animate.dock().shows_effects().then_some(|| {
                        animate_shader_editor::node_properties(shader_desk(animate)).any()
                    }),
                    || animate_sound_editor::placement(sound_desk(animate)),
                );
            }
            .fill_height()
            .transition(slide(Edge::Trailing))
            .keyed(INSPECTOR);
        }
    }
    .fill();

    let shortcuts = shortcuts(body, Command::pressed, Command::enabled, Command::run)
        .standard(Command::from_standard)
        .paused(dialogs::is_open(animate));
    let whole = container(shortcuts).fill();

    let mut layers = vec![
        drop_zone(whole)
            .content_first(true)
            .accepts(|offer: &DragOffer| offer.offers(URI_LIST).then(|| Accept::copy(URI_LIST)))
            .on_drop(|animate: &mut Animate, offer: DragOffer, _: DragAction| {
                if !(offer.is_ours() && animate.dropped_entry(&offer)) {
                    Animate::dropped(offer);
                }
            })
            .fill()
            .build()
            .keyed(dialogs::STAGE),
    ];
    layers.extend(dialogs::view(animate));
    column_of(layers).fill()
}

fn stage(animate: &Animate) -> impl View {
    let screen = Element::new(
        Screen::new(
            animate.viewport(),
            animate.stage(),
            animate.transport(),
            animate.timeline(),
            animate.aim(),
            |animate: &mut Animate, gesture: Gesture| match gesture {
                Gesture::Focus(marker) => animate.focus(marker),
                Gesture::Pose(after) => animate.preview(*after),
                Gesture::Express(expression, weight) => animate.express(|faces, weights| {
                    faces.express(weights, expression, weight);
                }),
                Gesture::Grasp(hold) => animate.grasp(*hold),
                Gesture::Hold(figure, hold) => animate.lay_hold(figure, *hold),
                Gesture::ReleaseHold(figure, hold) => animate.release_hold(figure, hold),
                Gesture::Pour(emitter, setting, value) => animate.apply(emitter, setting, value),
                Gesture::Attach {
                    setting,
                    anchor,
                    offset,
                } => animate.attach(setting, anchor, offset),
                Gesture::Wind(setting, value) => animate.apply(Blowing, setting, value),
                Gesture::Tailor(figure, cloth_settings) => {
                    animate.apply_cloth_settings(figure, cloth_settings)
                }
                Gesture::Place(node, by) => animate.place(node, by),
                Gesture::Arrange { role, settings } => animate.arrange(role, &settings),
                Gesture::DraftSound { track, levels } => animate.draft_sound_levels(track, &levels),
                Gesture::Sound { track, levels } => animate.apply_sound_levels(track, &levels),
                Gesture::RevertSound { track, levels } => {
                    animate.revert_sound_levels(track, &levels)
                }
                Gesture::ChooseTrack(track) => animate.choose_track(track),
            },
        )
        .framed(animate.output().resolution())
        .marking(animate.marked())
        .speakers(animate.speaker_marks()),
    )
    .grow(1.0);
    let corner = spacer()
        .height(0.0)
        .fill_width()
        .build()
        .keyed(CARDS_CORNER);
    let mut layers = vec![corner, screen];
    if !dialogs::is_open(animate)
        && let Some(cards) = cards(Desk::new(animate, Reach::new(studio)))
    {
        layers.push(cards);
    }
    column_of(layers).fill()
}
