use std::sync::Arc;

use bilibili_api::{Address, VideoDetail, sized_picture};
use rikka_app::prelude::*;
use social_playback::{Art, Clip, NowPlaying, Order, Track};

use crate::hub::Bili;
use crate::nav::Route;
use crate::player::{Status, Subject};
use crate::surface::SERVICE;

const ART: (u32, u32) = (480, 270);

impl Bili {
    pub(crate) fn announce(&self) {
        self.opener.playback_changed(SERVICE.slug);
    }

    pub(crate) fn playback_changed(&mut self) {
        self.playing.changed();
        self.announce();
    }

    pub(crate) fn now_playing(&self) -> NowPlaying {
        let Some(player) = self
            .player
            .as_ref()
            .filter(|player| player.status != Status::Offline && player.failure().is_none())
        else {
            return NowPlaying::Nothing;
        };
        let subject = &player.subject;
        if subject.title().is_empty() {
            return NowPlaying::Arriving;
        }
        let url = subject.address().url();
        NowPlaying::from(Clip {
            track: Track {
                id: format!("{}:{url}", SERVICE.slug),
                title: subject.title().to_owned(),
                artists: Some(subject.owner().name.clone())
                    .filter(|name| !name.is_empty())
                    .into_iter()
                    .collect(),
                length: player.duration().filter(|_| !player.is_live()),
                art: Some(subject.cover())
                    .filter(|cover| !cover.is_empty())
                    .map(|cover| Art::Web(sized_picture(cover, ART.0, ART.1))),
                url: Some(url),
                ..Track::default()
            },
            playing: player.status == Status::Resolving || player.is_playing(),
            ready: player.is_mounted(),
            position: player.position(),
            volume: player.audible(),
            next: self.up_next().is_some(),
            previous: self.before().is_some(),
        })
    }

    pub(crate) fn steer(&mut self, order: Order) {
        match order {
            Order::Toggle => self.play_pause(),
            Order::Stop => {
                if let Some(player) = &self.player {
                    player.halt();
                }
            }
            Order::SeekTo(at) => self.seek_to(at),
            Order::SetVolume(volume) => self.set_volume(volume),
            Order::Next => self.continue_with(self.up_next()),
            Order::Previous => self.continue_with(self.before()),
        }
    }

    pub(crate) fn continue_with(&self, route: Option<Route>) {
        if let (Some(view), Some(route)) = (self.watching_view(), route) {
            act_keyed(view, Bili::view_mut, move |bili: &mut Bili| {
                bili.go(route.clone());
            });
        }
    }

    fn playing_detail(&self) -> Option<(&Arc<VideoDetail>, u32)> {
        let Subject::Video { bvid, part, .. } = &self.player.as_ref()?.subject else {
            return None;
        };
        let view = self.views.get(&self.watching_view()?)?;
        Some((view.feeds.videos.ready(bvid)?, *part))
    }

    pub(crate) fn up_next(&self) -> Option<Route> {
        let (detail, part) = self.playing_detail()?;
        if let Some(route) = part_route(detail, part + 1) {
            return Some(route);
        }
        let next = collection_place(detail)
            .and_then(|(videos, at)| videos.get(at + 1))
            .or_else(|| detail.related.first())?;
        Some(Route::Video {
            bvid: next.bvid.clone(),
            part: None,
        })
    }

    fn before(&self) -> Option<Route> {
        let (detail, part) = self.playing_detail()?;
        if let Some(route) = part_route(detail, part.checked_sub(1)?) {
            return Some(route);
        }
        let (videos, at) = collection_place(detail)?;
        Some(Route::Video {
            bvid: videos.get(at.checked_sub(1)?)?.bvid.clone(),
            part: None,
        })
    }
}

impl Subject {
    pub(crate) fn address(&self) -> Address {
        match self {
            Subject::Video { bvid, part, .. } => Address::Video {
                bvid: bvid.clone(),
                part: Some(*part),
                at: None,
            },
            Subject::Live { room, .. } => Address::Room(*room),
        }
    }
}

fn part_route(detail: &VideoDetail, page: u32) -> Option<Route> {
    detail
        .parts
        .iter()
        .any(|part| part.page == page)
        .then(|| Route::Video {
            bvid: detail.video.bvid.clone(),
            part: Some(page),
        })
}

fn collection_place(detail: &VideoDetail) -> Option<(&[bilibili_api::Video], usize)> {
    let videos = &detail.collection.as_ref()?.videos;
    let at = videos
        .iter()
        .position(|video| video.bvid == detail.video.bvid)?;
    Some((videos, at))
}
