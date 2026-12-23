use animator_inspector::HoldEditing;
use animator_inspector::SurfacePicking;
use animator_inspector::{CARDS_CORNER, Desk, Reach, cards, inspector, refining_popup};
use animator_preferences::Layout;
use animator_stage::Blowing;
use animator_viewport::{Gesture, Screen};
use rikka_app::prelude::*;
use rikka_ui::{Accept, DragAction, DragOffer};
use rikka_widgets::row;

use crate::animator::{Animator, shelving, studio};
use crate::command::Command;
use crate::dialogs;
use crate::dock::{dock, shader_desk, sound_desk};

const URI_LIST: &str = "text/uri-list";
const INSPECTOR: &str = "animator.inspector";

pub(crate) fn view(animator: &Animator) -> impl View {
    let workspace = match animator.is_mmd() {
        true => crate::mmd::workspace(animator, stage(animator).any()).any(),
        false => {
            let ratio = animator.split().clone();
            split(
                Axis::Vertical,
                animator.split().first(),
                stage(animator),
                dock(animator),
            )
            .on_resize(move |share: f32| {
                ratio.set(share);
                skip_view();
            })
            .fill()
            .any()
        }
    };
    let page = match animator.layout() {
        Layout::Studio => 0,
        Layout::Mmd => 1,
    };
    let workspace = page_stack(page, workspace).grow(1.0).fill_height();
    let body = row! {
        animator_library_browser::library(animator_library_browser::Desk::new(
            animator,
            animator_library_browser::Reach::new(shelving),
        ));
        rule_upright();
        container(workspace).grow(1.0).fill_height();
        if animator.is_inspector_open() {
            row! {
                rule_upright();
                inspector(
                    Desk::new(animator, Reach::new(studio)),
                    || animator_shader_editor::effects_panel(shader_desk(animator)).any(),
                    || animator_sound_editor::placement(sound_desk(animator)),
                );
            }
            .fill_height()
            .transition(slide(Edge::Trailing))
            .keyed(INSPECTOR);
        }
    }
    .fill();

    let pressed = Command::resolver(animator.layout());
    let shortcuts = shortcuts(body, pressed, Command::enabled, Command::run)
        .standard(Command::from_standard)
        .paused(dialogs::is_open(animator));
    let whole = container(shortcuts).fill();

    let mut layers = vec![
        drop_zone(whole)
            .content_first(true)
            .accepts(|offer: &DragOffer| offer.offers(URI_LIST).then(|| Accept::copy(URI_LIST)))
            .on_drop(|animator: &mut Animator, offer: DragOffer, _: DragAction| {
                if !(offer.is_ours() && animator.dropped_entry(&offer)) {
                    Animator::dropped(offer);
                }
            })
            .fill()
            .build()
            .keyed(dialogs::STAGE),
    ];
    layers.extend(dialogs::view(animator));
    column_of(layers).fill()
}

fn stage(animator: &Animator) -> impl View {
    let screen = Element::new(
        Screen::new(
            animator.viewport(),
            animator.stage(),
            animator.transport(),
            animator.timeline(),
            animator.aim(),
            |animator: &mut Animator, gesture: Gesture| match gesture {
                Gesture::Focus(marker) => animator.focus(marker),
                Gesture::Pose(after) => animator.preview(*after),
                Gesture::Express(expression, weight) => animator.express(|faces, weights| {
                    faces.express(weights, expression, weight);
                }),
                Gesture::Grasp(hold) => animator.grasp(*hold),
                Gesture::Hold(figure, hold) => animator.lay_hold(figure, *hold),
                Gesture::ReleaseHold(figure, hold) => animator.release_hold(figure, hold),
                Gesture::Pour(emitter, setting, value) => animator.apply(emitter, setting, value),
                Gesture::Attach {
                    setting,
                    anchor,
                    offset,
                } => animator.attach(setting, anchor, offset),
                Gesture::Wind(setting, value) => animator.apply(Blowing, setting, value),
                Gesture::Tailor(figure, cloth_settings) => {
                    animator.apply_cloth_settings(figure, cloth_settings)
                }
                Gesture::Place(node, by) => animator.place(node, by),
                Gesture::PlaceLight { node, from, to } => animator.place_light(node, from, to),
                Gesture::ChooseLight(node) => animator.choose_light(node),
                Gesture::Arrange { role, settings } => animator.arrange(role, &settings),
                Gesture::DraftSound { track, levels } => {
                    animator.draft_sound_levels(track, &levels)
                }
                Gesture::Sound { track, levels } => animator.apply_sound_levels(track, &levels),
                Gesture::RevertSound { track, levels } => {
                    animator.revert_sound_levels(track, &levels)
                }
                Gesture::ChooseTrack(track) => animator.choose_track(track),
                Gesture::Surface(purpose, hit) => animator.surface_picked(purpose, hit),
                Gesture::CancelSurface => animator.cancel_surface_pick(),
            },
        )
        .framed(animator.output().resolution())
        .marking(animator.marked())
        .speakers(animator.speaker_marks())
        .tracing(animator.tracing()),
    )
    .grow(1.0);
    let corner = spacer()
        .height(0.0)
        .fill_width()
        .build()
        .keyed(CARDS_CORNER);
    let mut layers = vec![corner, screen];
    if !dialogs::is_open(animator) {
        let desk = Desk::new(animator, Reach::new(studio));
        layers.extend(cards(desk));
        layers.extend(refining_popup(desk));
    }
    column_of(layers).fill()
}
