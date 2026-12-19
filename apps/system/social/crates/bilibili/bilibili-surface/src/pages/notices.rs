use std::ops::Range;

use bilibili_api::{Notice, NoticeKind};
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use super::tabs_strip;
use crate::hub::Bili;
use crate::nav::Route;
use crate::{pictures, wording};

const KINDS: [NoticeKind; 3] = [NoticeKind::Reply, NoticeKind::Mention, NoticeKind::Like];
const FACE: f32 = 40.0;
const PICTURE: f32 = 64.0;

pub(crate) fn view(bili: &Bili, kind: NoticeKind) -> Element {
    let tabs = tabs_strip(
        vec![
            tr!("bilibili.notices.replies"),
            tr!("bilibili.notices.mentions"),
            tr!("bilibili.notices.likes"),
        ],
        KINDS.iter().position(|known| *known == kind).unwrap_or(0),
        |bili: &mut Bili, index: usize| {
            bili.retab(Route::Notices(
                KINDS.get(index).copied().unwrap_or(NoticeKind::Reply),
            ))
        },
    );
    let notices = bili.here().feeds.notices(kind);
    let listed: Vec<Notice> = notices
        .map(|notices| notices.notices.clone())
        .unwrap_or_default();
    let loading = notices.is_none_or(|notices| notices.loading);
    let error = notices.and_then(|notices| notices.error.clone());
    let more = notices.is_some_and(|notices| notices.next.is_some());
    let body = match (listed.is_empty(), loading, error) {
        (true, true, _) => super::loading(),
        (true, false, Some(error)) => super::failed(error, move |bili: &mut Bili| {
            bili.here_mut().feeds.forget_notices(kind);
            bili.load_notices(kind, false);
        }),
        (true, false, None) => {
            status_page(MaterialSymbol::NOTIFICATIONS, tr!("bilibili.notices.empty"))
                .fill()
                .any()
        }
        (false, _, _) => {
            let count = listed.len() + usize::from(loading);
            lazy_column(count, move |slot| match listed.get(slot.index) {
                Some(notice) => line(notice),
                None => super::loading(),
            })
            .estimate(FACE + 24.0)
            .gap(Space::NORMAL)
            .padding(Inset::all(super::grid::PADDING))
            .place(&bili.here().page_place)
            .shows(("bilibili-notices", kind as u8))
            .on_visible(move |bili: &mut Bili, shown: Range<usize>| {
                if more && shown.end + 3 >= count {
                    bili.load_notices(kind, true);
                } else {
                    skip_view();
                }
            })
            .fill()
            .any()
        }
    };
    super::framed(bili, tr!("bilibili.nav.notices"), None, Some(tabs), body)
}

fn line(notice: &Notice) -> Element {
    let headline = match (notice.kind, notice.others) {
        (NoticeKind::Reply, _) => tr!("bilibili.notices.replied", name = notice.user.name.as_str()),
        (NoticeKind::Mention, _) => tr!(
            "bilibili.notices.mentioned",
            name = notice.user.name.as_str()
        ),
        (NoticeKind::Like, 0) => tr!("bilibili.notices.liked", name = notice.user.name.as_str()),
        (NoticeKind::Like, others) => tr!(
            "bilibili.notices.liked-many",
            name = notice.user.name.as_str(),
            count = others as i64
        ),
    };
    let url = notice.url.clone();
    let mid = notice.user.mid;
    container(
        row! {
            container(pictures::face(&notice.user.face, &notice.user.name, FACE)).on_press(move |bili: &mut Bili| bili.open_user(mid));
            column! {
                text(headline).label().semibold();
                if !notice.said.is_empty() {
                    text(notice.said.clone()).label();
                }
                text(notice.title.clone()).caption().muted().no_wrap();
                text(wording::since(notice.at)).caption().muted();
            }
            .gap(Space::HAIR)
            .grow(1.0)
            .min_width(0.0);
            notice.picture.as_ref().map(|picture| pictures::framed(picture, PICTURE, PICTURE, 6.0));
        }
        .gap(Space::NORMAL)
        .align_items(Align::Start)
        .fill_width(),
    )
    .radius(Corner::Panel)
    .on_press(move |bili: &mut Bili| {
        if let Some(url) = url.clone() {
            bili.follow_url(url);
        }
    })
    .fill_width()
    .any()
}
