use animator_motion::Cut;
use animator_prop::PropKind;
use animator_ui::{framed, heading, key_controls, labelled};
use rikka_app::prelude::*;

use crate::Desk;

pub(super) fn cuts(desk: Desk<'_>) -> Element {
    let offered: Vec<Cut> = std::iter::once(Cut::Scene)
        .chain(
            desk.cast()
                .items_of(PropKind::Camera)
                .map(|track| Cut::Item(track.prop.name.clone())),
        )
        .collect();
    let now = desk.cut_now();
    let chosen = offered.iter().position(|cut| *cut == now);
    let labels: Vec<Label> = offered
        .iter()
        .map(|cut| match cut {
            Cut::Scene => tr!("animator.cut.scene"),
            Cut::Item(name) => Label::from(name.as_str()),
        })
        .collect();
    let frame = desk.transport().frame();
    let (here, keyed) = desk.cast().camera().map_or((false, false), |camera| {
        let cuts = camera.motion.cuts();
        (cuts.key(&(), frame).is_some(), !cuts.is_empty())
    });
    let reach = desk.reach();
    framed(vec![
        heading(animator_ui::cut_label()),
        labelled(
            tr!("animator.cut.shows"),
            combo(chosen)
                .options(labels)
                .on_select(desk.act_with(move |studio, index: usize| {
                    if let Some(cut) = offered.get(index) {
                        studio.cut_to(cut.clone());
                    }
                }))
                .focusless()
                .control_size(ControlSize::Small)
                .fill_width(),
            Some(key_controls(
                here,
                keyed,
                reach.act(|studio| studio.key_cut()),
                reach.act(|studio| studio.clear_cuts()),
            )),
        ),
    ])
}
