use animator_library::Format;
use rikka_app::prelude::*;
use rikka_model::Member;
use rikka_model::rk3d::BODY;
use rikka_widgets::{column, radio};

use super::STAGE;
use crate::animator::{Animator, MemberChoice};

const WIDTH: f32 = 460.0;
const LIST: f32 = 320.0;
const UNITY_ROOT: &str = "Assets/";

pub(super) fn sheet(choice: &MemberChoice) -> Element {
    let package = choice.package();
    let file = rikka_format::display_file_name(&package.path);
    let has_outfits = Format::from_path(&package.path) == Some(Format::Rk3d);
    let count = package.members.len() as u64;
    let options: Vec<Element> = package
        .members
        .iter()
        .enumerate()
        .map(|(index, member)| {
            radio(index == choice.chosen())
                .label(match has_outfits {
                    true => text(outfit(member)).build(),
                    false => column! {
                        text(member.label.clone());
                        text(place(member)).caption().muted();
                    }
                    .build(),
                })
                .on_select(move |animator: &mut Animator| animator.choose_member(index))
                .build()
        })
        .collect();
    dialog(
        tr!("animator.package.title", file = file.as_str()),
        scrollable(column_of(options).gap(Space::SNUG).fill_width())
            .max_height(LIST)
            .fill_width(),
    )
    .summary(match has_outfits {
        true => tr!("animator.package.outfits"),
        false => tr!("animator.package.summary", count = count),
    })
    .cancel(tr!("animator.package.skip"), Animator::skip_member)
    .accept(tr!("animator.package.accept"), Animator::settle_member)
    .width(WIDTH)
    .keyed(("animator-package-sheet", file))
    .centered_on(STAGE)
    .build()
}

fn outfit(member: &Member) -> Label {
    match member.name == BODY {
        true => tr!("animator.package.body_only"),
        false => Label::from(member.label.clone()),
    }
}

fn place(member: &Member) -> String {
    let inside = member.name.strip_prefix(UNITY_ROOT).unwrap_or(&member.name);
    inside
        .strip_suffix(&member.label)
        .map_or(inside, |folder| folder.trim_end_matches('/'))
        .to_owned()
}
