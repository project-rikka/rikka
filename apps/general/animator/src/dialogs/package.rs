use rikka_app::prelude::*;
use rikka_widgets::{column, radio};

use super::STAGE;
use crate::animator::{Animator, MemberChoice};
use crate::wording::file_name;

const WIDTH: f32 = 460.0;
const LIST: f32 = 320.0;
const UNITY_ROOT: &str = "Assets/";

pub(super) fn sheet(choice: &MemberChoice) -> Element {
    let package = choice.package();
    let file = file_name(&package.path);
    let options: Vec<Element> = package
        .members
        .iter()
        .enumerate()
        .map(|(index, member)| {
            let (folder, name) = split(member);
            radio(index == choice.chosen())
                .label(column! {
                    text(name.to_owned());
                    text(folder.to_owned()).caption().muted();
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
    .summary(tr!(
        "animator.package.summary",
        count = package.members.len() as u64
    ))
    .cancel(tr!("animator.package.skip"), Animator::skip_member)
    .accept(tr!("animator.package.accept"), Animator::settle_member)
    .width(WIDTH)
    .keyed(("animator-package-sheet", file))
    .centered_on(STAGE)
    .build()
}

fn split(member: &str) -> (&str, &str) {
    let inside = member.strip_prefix(UNITY_ROOT).unwrap_or(member);
    inside.rsplit_once('/').unwrap_or(("", inside))
}
