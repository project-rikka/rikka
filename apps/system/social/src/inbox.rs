use std::rc::Rc;

use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use social_kit::{Service, Thread};
use social_workspace::{PaneId, Pick};

use crate::social::Social;

const LIST: f32 = 320.0;
const ROW: f32 = 64.0;
const FACE: f32 = 40.0;

struct Line {
    thread: Thread,
    service: &'static Service,
}

pub(crate) fn view(social: &Social, pane: PaneId, pick: Option<&Pick>, place: &Place) -> Element {
    let threads = Rc::new(social.threads());
    let lines: Rc<Vec<Line>> = Rc::new(
        threads
            .iter()
            .filter_map(|thread| {
                Some(Line {
                    thread: thread.clone(),
                    service: social.surface(thread.service)?.service(),
                })
            })
            .collect(),
    );
    let chosen = pick.and_then(|pick| {
        lines.iter().map(|line| &line.thread).position(|thread| {
            thread.service == pick.service && thread.account == pick.account && thread.id == pick.id
        })
    });
    let list: Element = match threads.is_empty() {
        true => status_page(MaterialSymbol::INBOX, tr!("social.inbox.empty"))
            .fill()
            .any(),
        false => {
            let shown = Rc::clone(&lines);
            let named = Rc::clone(&lines);
            let picked = Rc::clone(&lines);
            lazy_column(lines.len(), move |slot| line(&shown[slot.index]))
                .uniform(Length::px(ROW))
                .place(place)
                .selected(chosen)
                .lit(true)
                .named(move |index| {
                    named.get(index).map_or(0, |line| {
                        let thread = &line.thread;
                        rikka_ui::hash_of((thread.service, &thread.account, &thread.id))
                    })
                })
                .on_select(move |social: &mut Social, index: usize| {
                    if let Some(thread) = picked.get(index).map(|line| &line.thread)
                        && let Some(service) = social.slug(thread.service)
                    {
                        social.pick(pane, service, thread.account.clone(), thread.id.clone());
                    }
                })
                .fill()
                .any()
        }
    };
    let opened = match pick.and_then(|pick| Some((social.surface(pick.service)?, pick.view))) {
        Some((surface, view)) => surface.view(view),
        None => status_page(MaterialSymbol::FORUM, tr!("social.inbox.pick"))
            .fill()
            .any(),
    };
    row! {
        container(list).width(LIST).fill_height();
        container(spacer()).width(1.0).fill_height().background(palette().outline);
        container(opened).grow(1.0).fill_height();
    }
    .fill()
    .any()
}

fn line(line: &Line) -> Element {
    let thread = &line.thread;
    let unread = thread.unread > 0 && !thread.muted;
    row! {
        social_surface::pictures::marked_face(
            line.service,
            thread.picture.as_deref(),
            &thread.title,
            FACE,
        );
        column! {
            row! {
                text(thread.title.clone())
                    .label()
                    .weight(if unread { font::BOLD } else { font::MEDIUM })
                    .no_wrap()
                    .grow(1.0)
                    .min_width(0.0);
                if let Some(when) = social_surface::time::since_millis(thread.at) {
                    text(when).caption().muted().no_wrap();
                }
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width();
            row! {
                text(crate::alerts::first_line(&thread.preview))
                    .caption()
                    .color(if unread { palette().text } else { palette().text_muted })
                    .no_wrap()
                    .grow(1.0)
                    .min_width(0.0);
                if unread {
                    count_badge(thread.unread);
                }
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width();
        }
        .gap(Space::HAIR)
        .grow(1.0)
        .min_width(0.0);
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .padding(Inset::xy(Space::NORMAL, Space::NONE))
    .height(ROW)
    .fill_width()
    .any()
}
