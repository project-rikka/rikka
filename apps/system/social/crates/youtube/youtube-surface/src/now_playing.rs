use rikka_app::prelude::*;
use social_kit::ViewId;
use social_playback::{Art, Clip, NowPlaying, Order, Track};
use youtube_api::{PlaylistId, Queue, Video};

use crate::nav::Place;
use crate::surface::SERVICE;
use crate::tube::Tube;

const ART: u32 = 320;

impl Tube {
    pub(crate) fn announce(&self) {
        self.opener.playback_changed(SERVICE.slug);
    }

    pub(crate) fn now_playing(&self) -> NowPlaying {
        let Some(player) = self
            .player
            .as_ref()
            .filter(|player| player.failure().is_none())
        else {
            return NowPlaying::Nothing;
        };
        let video = self.described(player);
        if video.title.is_empty() {
            return NowPlaying::Arriving;
        }
        let live = player.is_live() || video.is_live();
        NowPlaying::from(Clip {
            track: Track {
                id: format!("{}:{}", SERVICE.slug, video.id),
                artists: video
                    .channel
                    .iter()
                    .map(|channel| channel.name.clone())
                    .collect(),
                length: player.duration().filter(|_| !live),
                art: video
                    .thumbnails
                    .fitting(ART)
                    .map(|url| Art::Web(url.to_owned())),
                url: Some(match video.is_short() {
                    true => video.id.short_url(),
                    false => video.id.watch_url(),
                }),
                title: video.title,
                ..Track::default()
            },
            playing: player.is_resolving() || player.is_playing(),
            ready: player.is_mounted(),
            position: player.position(),
            volume: player.audible(),
            next: self.shorts_view().is_some() || self.up_next().is_some(),
            previous: match self.shorts_view().and_then(|view| self.views.get(&view)) {
                Some(view) => view.shorts.index > 0,
                None => self.queued_before().is_some(),
            },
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
            Order::Next => self.step(true),
            Order::Previous => self.step(false),
        }
    }

    fn step(&mut self, forward: bool) {
        if let Some(view) = self.shorts_view() {
            act_keyed(view, Tube::view_mut, move |tube: &mut Tube| {
                tube.step_short(forward);
            });
            return;
        }
        let video = match forward {
            true => self.up_next(),
            false => self.queued_before(),
        };
        if let Some(video) = video.cloned() {
            self.continue_with(video);
        }
    }

    pub(crate) fn continue_with(&mut self, video: Video) {
        match self.watching_view() {
            Some(view) => act_keyed(view, Tube::view_mut, move |tube: &mut Tube| {
                let queue = tube.queue_id();
                tube.watch(&video, queue);
            }),
            None => {
                let queue = self.playing_queue();
                let id = video.id.clone();
                self.start_player(video);
                self.prune();
                self.load_details(&id, queue);
            }
        }
    }

    pub(crate) fn forget_details(&mut self) {
        let queue = self.playing_queue();
        self.details.clear();
        if self.watching_view().is_some() || self.shorts_view().is_some() {
            return;
        }
        if let Some(id) = self.player.as_ref().map(|player| player.video.id.clone()) {
            unscoped(|| self.load_details(&id, queue));
        }
    }

    pub(crate) fn shorts_view(&self) -> Option<ViewId> {
        let playing = &self.player.as_ref()?.video;
        self.views
            .iter()
            .filter(|_| playing.is_short())
            .find(|(_, view)| {
                view.nav.current() == &Place::Shorts
                    && view
                        .shorts
                        .current()
                        .is_some_and(|short| short.id == playing.id)
            })
            .map(|(id, _)| *id)
    }

    fn playing_queue(&self) -> Option<PlaylistId> {
        let player = self.player.as_ref()?;
        let queue = self.watch_of(&player.video.id)?.queue.as_ref()?;
        Some(queue.id.clone())
    }

    pub(crate) fn queue_place(&self) -> Option<(&Queue, usize)> {
        let playing = &self.player.as_ref()?.video.id;
        let queue = self.watch_of(playing)?.queue.as_ref()?;
        let at = queue
            .videos
            .iter()
            .position(|video| &video.id == playing)
            .or(queue.current)?;
        Some((queue, at))
    }

    fn queued_before(&self) -> Option<&Video> {
        let (queue, at) = self.queue_place()?;
        queue.videos.get(at.checked_sub(1)?)
    }
}
