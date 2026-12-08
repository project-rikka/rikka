use installer_core::Step;
use rikka_app::prelude::*;
use rikka_widgets::row;

use crate::installer::Installer;
use crate::wording;

const DOT: f32 = 8.0;
const PILL: f32 = 28.0;

pub(super) fn indicator(installer: &Installer) -> impl View {
    let path: Vec<Step> = Step::path(installer.answers())
        .into_iter()
        .filter(|step| *step != Step::Install)
        .collect();
    let current = installer.step();
    let position = path.iter().position(|step| *step == current);
    let dots = path.iter().map(|step| {
        let (width, color) = match step.cmp(&current) {
            std::cmp::Ordering::Less => (DOT, palette().accent),
            std::cmp::Ordering::Equal => (PILL, palette().accent),
            std::cmp::Ordering::Greater => (DOT, palette().outline),
        };
        container(spacer())
            .background(color)
            .radius(CornerRadii::uniform(DOT / 2.0))
            .size(Length::px(width), Length::px(DOT))
            .animate(Motion::Standard)
            .tooltip(wording::step(*step))
            .build()
            .keyed(("installer-step-dot", step.index()))
    });
    row! {
        row_of(dots).gap(Space::TIGHT).align_items(Align::Center);
        spacer();
        if let Some(position) = position {
            text(tr!(
                "installer.step.position",
                at = position + 1,
                of = path.len()
            ))
            .caption()
            .muted()
            .odometer(Counting::Value((position + 1) as f64));
        }
    }
    .align_items(Align::Center)
    .fill_width()
}
