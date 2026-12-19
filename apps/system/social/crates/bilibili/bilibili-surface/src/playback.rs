use std::sync::Arc;
use std::time::Duration;

use bilibili_api::{
    Bvid, Danmaku, LiveEvent, LivePlay, LiveRoom, Mode, PlayInfo, PlayerInfo, RoomId, Subtitle,
    SubtitleTrack, Thread, Video, VideoDetail,
};
use rikka_app::prelude::*;
use social_kit::ViewId;

use crate::hub::Bili;
use crate::nav::Route;
use crate::player::{Heard, Player, Status, Subject};

const TICKING: &str = "bilibili-tick";
const TICK: Duration = Duration::from_millis(250);
const RESOLVE: &str = "bilibili-resolve";
const LIVE_FEED: &str = "bilibili-live-feed";
const KEEPING_VOLUME: &str = "bilibili-keep-volume";
const VOLUME_SETTLE: Duration = Duration::from_millis(500);
const HIDING: &str = "bilibili-controls-hide";
const HIDE_AFTER: Duration = Duration::from_secs(3);
const WHITE: u32 = 0x00FF_FFFF;
pub(crate) const MOST_DANMAKU: usize = 100;

impl Bili {
    pub(crate) fn start_playback(&mut self) {
        if let Some(hearing) = self.hearing.take() {
            stream(hearing, |bili: &mut Bili, heard: Heard| match heard {
                Heard::Ended => bili.ended(),
            });
        }
    }

    pub(crate) fn open_video(&mut self, bvid: Bvid, part: Option<u32>) {
        self.load_video(bvid.clone());
        self.load_comments(Thread::video(bvid.to_aid()), false);
        let part = part.unwrap_or(1).max(1);
        let same = self.player.as_ref().is_some_and(|player| {
            matches!(&player.subject, Subject::Video { bvid: playing, part: shown, .. } if *playing == bvid && *shown == part)
        });
        if same {
            return;
        }
        let known = self.here().feeds.find_video(&bvid);
        self.start_player(Subject::Video {
            bvid: bvid.clone(),
            cid: None,
            part,
            title: known
                .as_ref()
                .map(|video| video.title.clone())
                .unwrap_or_default(),
            cover: known
                .as_ref()
                .map(|video| video.cover.clone())
                .unwrap_or_default(),
            owner: known.map(|video| video.owner).unwrap_or_default(),
        });
        if let Some(detail) = self.here().feeds.videos.ready(&bvid).cloned() {
            self.adopt_detail(&detail);
        }
    }

    pub(crate) fn adopt_detail(&mut self, detail: &Arc<VideoDetail>) {
        let Some(player) = self.player.as_mut() else {
            return;
        };
        let Subject::Video {
            bvid,
            cid,
            part,
            title,
            cover,
            owner,
        } = &mut player.subject
        else {
            return;
        };
        if *bvid != detail.video.bvid {
            return;
        }
        title.clone_from(&detail.video.title);
        cover.clone_from(&detail.video.cover);
        owner.clone_from(&detail.video.owner);
        if cid.is_some() {
            return;
        }
        *cid = detail
            .parts
            .iter()
            .find(|known| known.page == *part)
            .map(|known| known.cid)
            .or(detail.video.cid);
        player.changed();
        self.playing.changed();
        self.resolve();
    }

    fn start_player(&mut self, subject: Subject) {
        self.stop_player();
        let client = self.client();
        self.player = Some(Player::new(subject, client, &self.preferences));
        self.playing.changed();
        unscoped(|| every_keyed(TICKING, TICK, |bili: &mut Bili| bili.tick()));
    }

    pub(crate) fn stop_player(&mut self) {
        if let Some(mut player) = self.player.take() {
            self.report_progress(&player);
            player.finish();
        }
        unscoped(|| {
            cancel(TICKING);
            cancel(LIVE_FEED);
            cancel(RESOLVE);
        });
        self.playing.changed();
        self.settle_fullscreen();
    }

    fn report_progress(&self, player: &Player) {
        if !self.preferences.choices.history || !player.client.is_signed_in() {
            return;
        }
        let (Some(bvid), Some(cid)) = (player.subject.bvid().cloned(), player.cid()) else {
            return;
        };
        let seconds = player.position().as_secs();
        let client = player.client.clone();
        unscoped(|| {
            spawn(
                async move { client.heartbeat(&bvid, bvid.to_aid(), cid, seconds).await },
                |_: &mut Bili, done: bilibili_api::Result<()>| {
                    skip_view();
                    if let Err(error) = done {
                        tracing::debug!("failed to record bilibili progress: {error}");
                    }
                },
            );
        });
    }

    fn resolve(&mut self) {
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let (Some(bvid), Some(cid)) = (player.subject.bvid().cloned(), player.cid()) else {
            return;
        };
        let client = player.client.clone();
        let info_client = client.clone();
        let (landing, info_landing) = (bvid.clone(), bvid.clone());
        let info_bvid = bvid.clone();
        unscoped(|| {
            spawn_keyed(
                RESOLVE,
                async move { client.play(&bvid, cid).await },
                move |bili: &mut Bili, info: bilibili_api::Result<PlayInfo>| {
                    bili.resolved(&landing, info)
                },
            );
            spawn_keyed(
                ("bilibili-player-info", cid.get()),
                async move { info_client.player_info(&info_bvid, cid).await },
                move |bili: &mut Bili, info: bilibili_api::Result<PlayerInfo>| match info {
                    Ok(info) => bili.player_info_landed(&info_landing, info),
                    Err(error) => {
                        skip_view();
                        tracing::debug!("no bilibili player info: {error}");
                    }
                },
            );
        });
    }

    fn resolved(&mut self, bvid: &Bvid, info: bilibili_api::Result<PlayInfo>) {
        let heard = self.heard.clone();
        let Some(player) = self.player.as_mut().filter(|player| player.is_video(bvid)) else {
            return;
        };
        match info {
            Ok(info) => player.mount_video(info, &self.preferences, &heard),
            Err(error) => {
                tracing::warn!("failed to resolve {bvid}: {error}");
                player.status = Status::Failed(match error {
                    bilibili_api::Error::Risk(_) => tr!("bilibili.notice.risk").to_string(),
                    error => error.to_string(),
                });
                player.changed();
            }
        }
        self.playing.changed();
    }

    fn player_info_landed(&mut self, bvid: &Bvid, info: PlayerInfo) {
        let wants = self.preferences.choices.subtitles;
        let Some(player) = self.player.as_mut().filter(|player| player.is_video(bvid)) else {
            return;
        };
        player.adopt_info(info);
        let first = player
            .tracks
            .iter()
            .find(|track| !track.automatic)
            .or(player.tracks.first())
            .cloned();
        if wants && let Some(track) = first {
            self.show_subtitle(Some(track));
        }
    }

    fn tick(&mut self) {
        skip_view();
        let Some(player) = self.player.as_mut() else {
            return;
        };
        if player.status != Status::Ready {
            return;
        }
        if let (Some(segment), Some(cid), Some(aid)) =
            (player.wanted_segment(), player.cid(), player.aid())
        {
            player.segments.insert(segment);
            let client = player.client.clone();
            let landing = cid;
            unscoped(|| {
                spawn_keyed(
                    ("bilibili-danmaku", cid.get(), segment),
                    async move { client.danmaku(cid, aid, segment).await },
                    move |bili: &mut Bili, danmaku: bilibili_api::Result<Vec<Danmaku>>| {
                        let Some(player) = bili
                            .player
                            .as_mut()
                            .filter(|player| player.cid() == Some(landing))
                        else {
                            return;
                        };
                        match danmaku {
                            Ok(danmaku) => player.add_danmaku(danmaku),
                            Err(error) => {
                                player.segments.remove(&segment);
                                tracing::debug!(
                                    "failed to load danmaku segment {segment}: {error}"
                                );
                            }
                        }
                    },
                );
            });
        }
        if self.preferences.choices.history
            && let Some(player) = self.player.as_mut()
            && player.client.is_signed_in()
            && let Some(seconds) = player.heartbeat_due()
            && let (Some(bvid), Some(cid)) = (player.subject.bvid().cloned(), player.cid())
        {
            let client = player.client.clone();
            unscoped(|| {
                spawn(
                    async move { client.heartbeat(&bvid, bvid.to_aid(), cid, seconds).await },
                    |_: &mut Bili, done: bilibili_api::Result<()>| {
                        skip_view();
                        if let Err(error) = done {
                            tracing::debug!("bilibili heartbeat failed: {error}");
                        }
                    },
                );
            });
        }
    }

    pub(crate) fn ended(&mut self) {
        let Some(player) = &self.player else {
            return;
        };
        self.report_progress(player);
        if !self.preferences.choices.autoplay {
            return;
        }
        let Some(next) = self.up_next() else {
            return;
        };
        match self.watching_view() {
            Some(view) => act_keyed(view, Bili::view_mut, move |bili: &mut Bili| {
                bili.go(next.clone())
            }),
            None => skip_view(),
        }
    }

    pub(crate) fn up_next(&self) -> Option<Route> {
        let player = self.player.as_ref()?;
        let Subject::Video { bvid, part, .. } = &player.subject else {
            return None;
        };
        let view = self.watching_view().and_then(|id| self.views.get(&id))?;
        let detail = view.feeds.videos.ready(bvid)?;
        if detail.parts.iter().any(|known| known.page == part + 1) {
            return Some(Route::Video {
                bvid: bvid.clone(),
                part: Some(part + 1),
            });
        }
        let next = detail
            .collection
            .as_ref()
            .and_then(|collection| {
                let at = collection
                    .videos
                    .iter()
                    .position(|video| &video.bvid == bvid)?;
                collection.videos.get(at + 1).cloned()
            })
            .or_else(|| detail.related.first().cloned())?;
        Some(Route::Video {
            bvid: next.bvid,
            part: None,
        })
    }

    pub(crate) fn watching_view(&self) -> Option<ViewId> {
        self.view_watching(|_| true)
    }

    pub(crate) fn showing_view(&self) -> Option<ViewId> {
        self.view_watching(|view| *view.shown)
    }

    fn view_watching(&self, counts: impl Fn(&crate::hub::BiliView) -> bool) -> Option<ViewId> {
        let player = self.player.as_ref()?;
        self.views
            .iter()
            .find(|(_, view)| {
                counts(view)
                    && match (view.nav.top(), &player.subject) {
                        (Route::Video { bvid, .. }, Subject::Video { bvid: playing, .. }) => {
                            bvid == playing
                        }
                        (Route::Room(room), Subject::Live { room: playing, .. }) => room == playing,
                        _ => false,
                    }
            })
            .map(|(id, _)| *id)
    }

    pub(crate) fn open_room(&mut self, room: RoomId) {
        self.load_room(room);
        if self
            .player
            .as_ref()
            .is_some_and(|player| player.subject.room() == Some(room))
        {
            return;
        }
        let known = self.here().feeds.rooms.ready(&room).cloned();
        self.start_player(Subject::Live {
            room,
            title: known
                .as_ref()
                .map(|info| info.title.clone())
                .unwrap_or_default(),
            cover: known
                .as_ref()
                .map(|info| info.cover.clone())
                .unwrap_or_default(),
            anchor: known.map(|info| info.anchor.clone()).unwrap_or_default(),
        });
        let client = self.client();
        let feed = client.live_feed(room);
        let me = client.me();
        let signed_in = client.is_signed_in();
        unscoped(|| {
            spawn_keyed(
                RESOLVE,
                async move { client.room_play(room, None).await },
                move |bili: &mut Bili, play: bilibili_api::Result<LivePlay>| {
                    bili.live_resolved(room, play)
                },
            );
            stream_keyed(
                LIVE_FEED,
                feed,
                move |bili: &mut Bili, event: LiveEvent| match bili
                    .player
                    .as_mut()
                    .filter(|player| player.subject.room() == Some(room))
                {
                    Some(player) => player.hear_live(event, me),
                    None => skip_view(),
                },
            );
        });
        if signed_in {
            let client = self.client();
            unscoped(|| {
                spawn(
                    async move { client.enter_room(room).await },
                    |_: &mut Bili, done: bilibili_api::Result<()>| {
                        skip_view();
                        if let Err(error) = done {
                            tracing::debug!("bilibili room entry failed: {error}");
                        }
                    },
                );
            });
        }
    }

    pub(crate) fn adopt_room(&mut self, info: &Arc<LiveRoom>) {
        if let Some(player) = self.player.as_mut()
            && let Subject::Live {
                room,
                title,
                cover,
                anchor,
            } = &mut player.subject
            && *room == info.room
        {
            title.clone_from(&info.title);
            cover.clone_from(&info.cover);
            anchor.clone_from(&info.anchor);
            player.changed();
            self.playing.changed();
        }
    }

    fn live_resolved(&mut self, room: RoomId, play: bilibili_api::Result<LivePlay>) {
        let heard = self.heard.clone();
        let Some(player) = self
            .player
            .as_mut()
            .filter(|player| player.subject.room() == Some(room))
        else {
            return;
        };
        match play {
            Ok(play) => player.mount_live(play, &heard),
            Err(error) => {
                player.status = Status::Failed(error.to_string());
                player.changed();
            }
        }
        self.playing.changed();
    }

    pub(crate) fn seek_video(&mut self, bvid: &Bvid, at: Duration) {
        if let Some(player) = self.player.as_mut().filter(|player| player.is_video(bvid)) {
            player.seek(at);
        }
    }

    pub(crate) fn play_pause(&mut self) {
        if self
            .player
            .as_ref()
            .is_some_and(|player| !player.is_playing() && player.is_stale())
        {
            self.renew_streams();
            return;
        }
        if let Some(player) = self.player.as_mut() {
            player.play_pause();
        }
    }

    pub(crate) fn toggle_play(&mut self) {
        self.play_pause();
        self.wake_controls();
    }

    fn renew_streams(&mut self) {
        let Some(player) = self.player.as_mut() else {
            return;
        };
        player.pending = Some(player.position());
        player.finish();
        player.status = Status::Resolving;
        player.changed();
        self.resolve();
    }

    pub(crate) fn seek_to(&mut self, at: Duration) {
        if self.player.as_ref().is_some_and(Player::is_stale) {
            if let Some(player) = self.player.as_mut() {
                player.pending = Some(at);
            }
            self.renew_streams();
        } else if let Some(player) = self.player.as_mut() {
            player.seek(at);
        }
        skip_view();
    }

    pub(crate) fn skip_by(&mut self, seconds: f32) {
        if let Some(target) = self
            .player
            .as_ref()
            .filter(|player| !player.is_live())
            .map(|player| player.skip_target(seconds))
        {
            self.seek_to(target);
        }
        self.wake_controls();
    }

    pub(crate) fn set_volume(&mut self, volume: f32) {
        if let Some(player) = self.player.as_mut() {
            player.set_volume(volume);
        }
        self.keep_volume(volume);
    }

    pub(crate) fn nudge_volume(&mut self, up: bool) {
        if let Some(player) = self.player.as_mut() {
            player.nudge_volume(up);
            let volume = player.volume();
            self.keep_volume(volume);
        }
        self.wake_controls();
    }

    fn keep_volume(&mut self, volume: f32) {
        unscoped(|| {
            after_keyed(KEEPING_VOLUME, VOLUME_SETTLE, move |bili: &mut Bili| {
                bili.preferences.choices.volume = volume;
                bili.preferences.save();
                skip_view();
            });
        });
    }

    pub(crate) fn toggle_mute(&mut self) {
        if let Some(player) = self.player.as_mut() {
            player.toggle_mute();
        }
    }

    pub(crate) fn set_ceiling(&mut self, ceiling: Option<u32>) {
        let stays = self
            .player
            .as_ref()
            .is_none_or(|player| player.ceiling == ceiling);
        if !self.adjust_preferences(|choices| choices.ceiling = ceiling) && stays {
            return;
        }
        if let Some(player) = self.player.as_mut() {
            player.ceiling = ceiling;
        }
        self.remount_player();
    }

    pub(crate) fn set_codec(&mut self, codec: crate::preferences::CodecChoice) {
        if self.adjust_preferences(|choices| choices.codec = codec) {
            self.remount_player();
        }
    }

    fn remount_player(&mut self) {
        if self.player.as_ref().is_some_and(Player::is_stale) {
            self.renew_streams();
            return;
        }
        let heard = self.heard.clone();
        if let Some(player) = self.player.as_mut() {
            player.remount(&self.preferences, &heard);
        }
    }

    pub(crate) fn change_preferences(
        &mut self,
        change: impl FnOnce(&mut crate::preferences::Choices),
    ) {
        self.adjust_preferences(change);
    }

    fn adjust_preferences(
        &mut self,
        change: impl FnOnce(&mut crate::preferences::Choices),
    ) -> bool {
        let before = self.preferences.choices.clone();
        change(&mut self.preferences.choices);
        if self.preferences.choices == before {
            return false;
        }
        self.preferences.save();
        self.chosen.changed();
        true
    }

    pub(crate) fn show_subtitle(&mut self, track: Option<SubtitleTrack>) {
        let Some(player) = self.player.as_mut() else {
            return;
        };
        let Some(track) = track else {
            player.shown = None;
            player.changed();
            self.change_preferences(|choices| choices.subtitles = false);
            return;
        };
        player.shown = Some((track.clone(), None));
        player.changed();
        let client = player.client.clone();
        let url = track.url.clone();
        unscoped(|| {
            spawn_keyed(
                "bilibili-subtitle",
                async move { client.subtitle(&url).await },
                move |bili: &mut Bili, subtitle: bilibili_api::Result<Subtitle>| {
                    let Some(player) = bili.player.as_mut() else {
                        return;
                    };
                    match (subtitle, &mut player.shown) {
                        (Ok(subtitle), Some((shown, loaded))) if shown.url == track.url => {
                            *loaded = Some(Arc::new(subtitle));
                        }
                        (Err(error), _) => {
                            tracing::warn!("failed to load subtitles: {error}");
                            player.shown = None;
                        }
                        _ => {}
                    }
                    player.changed();
                },
            );
        });
        self.change_preferences(|choices| choices.subtitles = true);
    }

    pub(crate) fn toggle_danmaku(&mut self) {
        self.change_preferences(|choices| choices.danmaku.shown = !choices.danmaku.shown);
    }

    pub(crate) fn send_danmaku(&mut self) {
        let Some(client) = self.signed_client() else {
            return;
        };
        let text: String = self
            .here()
            .danmaku_draft
            .text()
            .trim()
            .chars()
            .take(MOST_DANMAKU)
            .collect();
        if text.is_empty() {
            return;
        }
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let position = player.position();
        let target = match &player.subject {
            Subject::Video {
                bvid,
                cid: Some(cid),
                ..
            } => Ok((bvid.clone(), *cid)),
            Subject::Live { room, .. } => Err(*room),
            Subject::Video { cid: None, .. } => return,
        };
        let shown = text.clone();
        spawn_keyed(
            "bilibili-danmaku-send",
            async move {
                match target {
                    Ok((bvid, cid)) => {
                        client
                            .send_danmaku(
                                &bvid,
                                cid,
                                &text,
                                position.as_millis() as u64,
                                WHITE,
                                Mode::Scroll,
                            )
                            .await
                    }
                    Err(room) => client.send_live(room, &text).await,
                }
            },
            move |bili: &mut Bili, sent: bilibili_api::Result<()>| match sent {
                Ok(()) => {
                    bili.here_mut().danmaku_draft.set_text("");
                    if let Some(player) = bili.player.as_mut() {
                        player.add_own_danmaku(&shown, WHITE, Mode::Scroll);
                    }
                }
                Err(error) => bili.failed(&error),
            },
        );
    }

    pub(crate) fn toggle_fullscreen(&mut self) {
        let entering = !self.is_fullscreen();
        self.fullscreen.set(entering.then(Bili::here_id));
        request_window(WindowRequest::Fullscreen(entering));
    }

    pub(crate) fn is_fullscreen(&self) -> bool {
        self.fullscreen.is_some() && *self.fullscreen == scope_key::<ViewId>()
    }

    pub(crate) fn settle_fullscreen(&mut self) {
        if self
            .fullscreen
            .is_some_and(|view| self.showing_view() != Some(view))
        {
            self.fullscreen.set(None);
            request_window(WindowRequest::Fullscreen(false));
        }
    }

    pub(crate) fn leave_fullscreen(&mut self) {
        if self.fullscreen.take().is_some() {
            request_window(WindowRequest::Fullscreen(false));
        } else {
            skip_view();
        }
    }

    pub(crate) fn wake_controls(&mut self) {
        if !*self.here().controls {
            self.here_mut().controls.set(true);
        }
        after_keyed(HIDING, HIDE_AFTER, |bili: &mut Bili| {
            let playing = bili.player.as_ref().is_some_and(Player::is_playing);
            if playing && *bili.here().controls {
                bili.here_mut().controls.set(false);
            } else {
                skip_view();
            }
        });
    }

    pub(crate) fn controls_left(&mut self) {
        let playing = self.player.as_ref().is_some_and(Player::is_playing);
        if playing && *self.here().controls {
            self.here_mut().controls.set(false);
        } else {
            skip_view();
        }
    }

    pub(crate) fn reopen_playing(&mut self) {
        let Some(player) = &self.player else {
            return;
        };
        let address = match &player.subject {
            Subject::Video { bvid, part, .. } => bilibili_api::Address::Video {
                bvid: bvid.clone(),
                part: Some(*part),
                at: None,
            },
            Subject::Live { room, .. } => bilibili_api::Address::Room(*room),
        };
        self.opener.open(
            crate::surface::SERVICE.slug,
            social_kit::Opening::Address(social_kit::Address::new(None, address.url())),
        );
    }

    pub(crate) fn closing(&mut self) {
        self.stop_player();
        self.closing_downloads();
    }

    pub(crate) fn watch(&mut self, video: &Video) {
        self.go(Route::Video {
            bvid: video.bvid.clone(),
            part: None,
        });
    }
}
