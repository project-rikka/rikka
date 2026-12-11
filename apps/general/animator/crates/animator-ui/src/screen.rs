use animator_screen::{Fit, SourceKind};
use rikka_app::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScreenPick {
    Camera(String),
    Video,
    Image,
    Mirror,
}

pub fn screen_source_label(kind: SourceKind) -> Label {
    match kind {
        SourceKind::Off => tr!("animator.screen.source.off"),
        SourceKind::Camera => tr!("animator.screen.source.camera"),
        SourceKind::Video => tr!("animator.screen.source.video"),
        SourceKind::Image => tr!("animator.screen.source.image"),
        SourceKind::Mirror => tr!("animator.screen.source.mirror"),
    }
}

pub fn screen_fit_label(fit: Fit) -> Label {
    match fit {
        Fit::Fill => tr!("animator.screen.fit.fill"),
        Fit::Fit => tr!("animator.screen.fit.fit"),
        Fit::Stretch => tr!("animator.screen.fit.stretch"),
    }
}

pub fn screen_picks(
    cameras: &[String],
    item: impl Fn(Label, ScreenPick) -> MenuItem,
) -> Vec<MenuItem> {
    let shown: Vec<MenuItem> = match cameras.is_empty() {
        true => vec![menu_item(tr!("animator.screen.pick.no_cameras")).enabled(false)],
        false => cameras
            .iter()
            .map(|name| item(Label::from(name.as_str()), ScreenPick::Camera(name.clone())))
            .collect(),
    };
    vec![
        menu_item(tr!("animator.screen.pick.camera"))
            .submenu(true)
            .items(shown),
        item(tr!("animator.screen.pick.video"), ScreenPick::Video),
        item(tr!("animator.screen.pick.image"), ScreenPick::Image),
        item(tr!("animator.screen.pick.mirror"), ScreenPick::Mirror),
    ]
}
