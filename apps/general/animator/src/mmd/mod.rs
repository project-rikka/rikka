mod action;
mod menus;

pub(crate) use action::MmdAction;
pub(crate) use menus::menus;

use animator_mmd_layout::{STRIP_HEIGHT, frame_footer, frame_header, strip};
use rikka_app::prelude::*;
use rikka_widgets::column;

use crate::animator::{Animator, console};
use crate::{bar, dock};

const FRAME_WINDOW_MIN: f32 = 300.0;

pub(crate) fn desk(animator: &Animator) -> animator_mmd_layout::Desk<'_> {
    animator_mmd_layout::Desk::new(animator, animator_mmd_layout::Reach::new(console))
}

pub(crate) fn workspace(animator: &Animator, stage: Element) -> impl View {
    let ratio = animator.frame_split().clone();
    let viewing = match dock::extra(animator) {
        Some(extra) => {
            let resized = animator.split().clone();
            split(Axis::Vertical, animator.split().first(), stage, extra)
                .on_resize(move |share: f32| {
                    resized.set(share);
                    skip_view();
                })
                .fill()
                .any()
        }
        None => stage,
    };
    let upper = split(
        Axis::Horizontal,
        ratio.first(),
        frame_window(animator),
        viewing,
    )
    .on_resize(move |share: f32| {
        ratio.set(share);
        skip_view();
    })
    .fill();
    let notice = animator
        .notice()
        .cloned()
        .map(|notice| motion::unfold("mmd-notice", bar::notice_row(notice)));
    column! {
        container(upper).grow(1.0).fill_width();
        if let Some(notice) = notice {
            notice;
        }
        rule();
        container(strip(desk(animator)))
            .background(palette().background)
            .height(STRIP_HEIGHT)
            .fill_width();
    }
    .fill()
}

fn frame_window(animator: &Animator) -> impl View {
    let desk = desk(animator);
    column! {
        frame_header(desk);
        rule();
        container(dock::timeline(animator)).grow(1.0).fill_width();
        rule();
        frame_footer(desk);
    }
    .min_width(FRAME_WINDOW_MIN)
    .fill()
}
