use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use bilibili_api::{
    Aid, Bvid, Chapter, Cid, Danmaku, LiveEvent, LivePlay, Mid, Mode, Owner, PlayInfo, PlayerInfo,
    RoomId, Sound, Subtitle, SubtitleTrack,
};
use bilibili_danmaku::{Item, Kind};
use futures_channel::mpsc::UnboundedSender;
use rikka_app::prelude::*;
use rikka_movie::{Movie, MovieEvent};
use rikka_ui::Observers;

use crate::preferences::Preferences;
use crate::streams::{ChatLine, DanmakuFeed, LiveLog};

const STEP_VOLUME: f32 = 0.05;
const CLOCK_GRAIN_MS: u128 = 250;
const SEGMENT_AHEAD: Duration = Duration::from_secs(30);
const SEGMENT_RETRY: Duration = Duration::from_secs(30);
const HEARTBEAT_EVERY: Duration = Duration::from_secs(15);
const LIVE_ID_BASE: u64 = 1 << 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Heard {
    Changed,
    Ended,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Subject {
    Video {
        bvid: Bvid,
        cid: Option<Cid>,
        part: u32,
        title: String,
        cover: String,
        owner: Owner,
    },
    Live {
        room: RoomId,
        title: String,
        cover: String,
        anchor: Owner,
    },
}

impl Subject {
    pub(crate) fn title(&self) -> &str {
        match self {
            Subject::Video { title, .. } | Subject::Live { title, .. } => title,
        }
    }

    pub(crate) fn cover(&self) -> &str {
        match self {
            Subject::Video { cover, .. } | Subject::Live { cover, .. } => cover,
        }
    }

    pub(crate) fn owner(&self) -> &Owner {
        match self {
            Subject::Video { owner, .. } => owner,
            Subject::Live { anchor, .. } => anchor,
        }
    }

    pub(crate) fn bvid(&self) -> Option<&Bvid> {
        match self {
            Subject::Video { bvid, .. } => Some(bvid),
            Subject::Live { .. } => None,
        }
    }

    pub(crate) fn room(&self) -> Option<RoomId> {
        match self {
            Subject::Live { room, .. } => Some(*room),
            Subject::Video { .. } => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    Resolving,
    Ready,
    Failed(String),
    Offline,
}

#[derive(Clone)]
pub(crate) struct Clock {
    movie: Movie,
    clock: Arc<Observers>,
}

impl Clock {
    pub(crate) fn position(&self) -> Duration {
        self.clock.read();
        self.movie.position()
    }
}

pub(crate) struct Player {
    pub(crate) subject: Subject,
    pub(crate) client: bilibili_client::Client,
    pub(crate) status: Status,
    pub(crate) info: Option<Arc<PlayInfo>>,
    pub(crate) live: Option<Arc<LivePlay>>,
    movie: Option<Movie>,
    seen: Arc<Observers>,
    clock: Arc<Observers>,
    pub(crate) ceiling: Option<u32>,
    volume: f32,
    muted: bool,
    pub(crate) pending: Option<Duration>,
    pub(crate) danmaku: Arc<DanmakuFeed>,
    pub(crate) segments: BTreeSet<u32>,
    failed_segments: HashMap<u32, Instant>,
    pub(crate) log: Arc<LiveLog>,
    pub(crate) live_origin: Instant,
    pub(crate) tracks: Vec<SubtitleTrack>,
    pub(crate) shown: Option<(SubtitleTrack, Option<Arc<Subtitle>>)>,
    pub(crate) chapters: Vec<Chapter>,
    last_beat: Instant,
    live_serial: u64,
}

impl std::fmt::Debug for Player {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Player")
            .field("subject", &self.subject)
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

impl Player {
    pub(crate) fn new(
        subject: Subject,
        client: bilibili_client::Client,
        preferences: &Preferences,
    ) -> Player {
        let danmaku = match &subject {
            Subject::Video { bvid, part, .. } => {
                DanmakuFeed::new(rikka_ui::hash_of((bvid, part)), false)
            }
            Subject::Live { room, .. } => DanmakuFeed::new(rikka_ui::hash_of(room), true),
        };
        Player {
            subject,
            client,
            status: Status::Resolving,
            info: None,
            live: None,
            movie: None,
            seen: Arc::new(Observers::new()),
            clock: Arc::new(Observers::new()),
            ceiling: preferences.choices.ceiling,
            volume: preferences.choices.volume,
            muted: false,
            pending: None,
            danmaku: Arc::new(danmaku),
            segments: BTreeSet::new(),
            failed_segments: HashMap::new(),
            log: Arc::new(LiveLog::default()),
            live_origin: Instant::now(),
            tracks: Vec::new(),
            shown: None,
            chapters: Vec::new(),
            last_beat: Instant::now(),
            live_serial: 0,
        }
    }

    pub(crate) fn changed(&self) {
        self.seen.changed();
    }

    pub(crate) fn read(&self) {
        self.seen.read();
    }

    pub(crate) fn is_video(&self, bvid: &Bvid) -> bool {
        self.subject.bvid() == Some(bvid)
    }

    pub(crate) fn cid(&self) -> Option<Cid> {
        match &self.subject {
            Subject::Video { cid, .. } => *cid,
            Subject::Live { .. } => None,
        }
    }

    pub(crate) fn aid(&self) -> Option<Aid> {
        self.subject.bvid().map(Bvid::to_aid)
    }

    pub(crate) fn is_live(&self) -> bool {
        matches!(self.subject, Subject::Live { .. })
    }

    pub(crate) fn mount_video(
        &mut self,
        info: PlayInfo,
        preferences: &Preferences,
        heard: &UnboundedSender<Heard>,
    ) {
        let at = self.pending.take().or(info.resume).unwrap_or_default();
        self.info = Some(Arc::new(info));
        self.status = Status::Ready;
        self.mount(at, true, preferences, heard);
    }

    fn mount(
        &mut self,
        at: Duration,
        playing: bool,
        preferences: &Preferences,
        heard: &UnboundedSender<Heard>,
    ) {
        let Some(info) = self.info.clone() else {
            return;
        };
        let order = preferences.choices.codec.order();
        let movie = match info.pick(self.ceiling, &order, Sound::Standard) {
            Some(pick) => {
                let Some(picture) = pick.video.source.best() else {
                    self.status = Status::Failed(tr!("bilibili.player.no-stream").to_string());
                    return;
                };
                let picture = bilibili_client::video_locator(picture);
                match pick.audio.and_then(|audio| audio.source.best()) {
                    Some(sound) => {
                        Movie::with_soundtrack(picture, bilibili_client::video_locator(sound))
                    }
                    None => Movie::open(picture),
                }
            }
            None => match info.progressive.as_ref().and_then(|source| source.best()) {
                Some(url) => Movie::open(bilibili_client::video_locator(url)),
                None => {
                    self.status = Status::Failed(tr!("bilibili.player.no-stream").to_string());
                    return;
                }
            },
        };
        self.watch(movie, at, playing, heard);
    }

    pub(crate) fn mount_live(&mut self, play: LivePlay, heard: &UnboundedSender<Heard>) {
        let url = play.url.clone();
        let live = play.live;
        self.live = Some(Arc::new(play));
        match (live, url) {
            (true, Some(url)) => {
                self.status = Status::Ready;
                let movie = Movie::open(bilibili_client::stream_locator(
                    &url,
                    bilibili_api::live::LIVE_REFERER,
                ));
                self.watch(movie, Duration::ZERO, true, heard);
            }
            (false, _) => {
                self.status = Status::Offline;
                self.seen.changed();
            }
            (true, None) => {
                self.status = Status::Failed(tr!("bilibili.player.no-stream").to_string());
                self.seen.changed();
            }
        }
    }

    fn watch(&mut self, movie: Movie, at: Duration, playing: bool, heard: &UnboundedSender<Heard>) {
        movie.set_volume(self.audible());
        let seen = Arc::clone(&self.seen);
        let clock = Arc::clone(&self.clock);
        let picture = movie.video().downgrade();
        let grain = AtomicU64::new(u64::MAX);
        let heard = heard.clone();
        let tell = move |event: Heard| {
            if heard.unbounded_send(event).is_err() {
                tracing::debug!("the window closed as a bilibili video played");
            }
        };
        movie.on_change(move |event| match event {
            MovieEvent::Progressed => {
                let Some(picture) = picture.upgrade() else {
                    return;
                };
                let step = (picture.position().as_millis() / CLOCK_GRAIN_MS) as u64;
                if grain.swap(step, Ordering::Relaxed) != step {
                    clock.changed();
                }
            }
            MovieEvent::Changed => {
                seen.changed();
                clock.changed();
                tell(Heard::Changed);
            }
            MovieEvent::Ended => {
                seen.changed();
                tell(Heard::Ended);
            }
        });
        if !at.is_zero() {
            movie.seek(at);
        }
        if playing {
            movie.play();
        }
        self.movie = Some(movie);
        self.seen.changed();
        self.clock.changed();
    }

    pub(crate) fn remount(&mut self, preferences: &Preferences, heard: &UnboundedSender<Heard>) {
        let at = self.position();
        let playing = self.is_playing();
        if let Some(movie) = self.movie.take() {
            movie.pause();
        }
        self.mount(at, playing, preferences, heard);
    }

    pub(crate) fn adopt_info(&mut self, info: PlayerInfo) {
        self.tracks = info.subtitles;
        self.chapters = info.chapters;
        if self.pending.is_none()
            && self.movie.is_none()
            && let Some((cid, at)) = info.resume
            && Some(cid) == self.cid()
        {
            self.pending = Some(at);
        }
        self.seen.changed();
    }

    pub(crate) fn add_danmaku(&mut self, danmaku: Vec<Danmaku>) {
        if danmaku.is_empty() {
            return;
        }
        self.danmaku.add(
            danmaku
                .into_iter()
                .filter(|item| item.mode.is_shown())
                .map(|item| Item {
                    id: item.id,
                    at: item.at,
                    text: Arc::from(item.text.as_str()),
                    kind: kind(item.mode),
                    size: item.size as f32,
                    color: item.color,
                    weight: item.weight,
                    own: false,
                }),
        );
    }

    fn live_item(&mut self, text: &str, color: u32, mode: Mode, own: bool) -> Item {
        self.live_serial += 1;
        Item {
            id: LIVE_ID_BASE + self.live_serial,
            at: match self.is_live() {
                true => self.live_origin.elapsed(),
                false => self.position(),
            },
            text: Arc::from(text),
            kind: kind(mode),
            size: 25.0,
            color,
            weight: 10,
            own,
        }
    }

    pub(crate) fn add_own_danmaku(&mut self, text: &str, color: u32, mode: Mode) {
        let item = self.live_item(text, color, mode, true);
        self.danmaku.add([item]);
    }

    pub(crate) fn hear_live(&mut self, event: LiveEvent, me: Option<Mid>) {
        match event {
            LiveEvent::Danmaku(danmaku) => {
                let own = me.is_some_and(|me| me == danmaku.uid && me.get() > 0);
                if !own {
                    let item = self.live_item(&danmaku.text, danmaku.color, Mode::Scroll, false);
                    self.danmaku.add([item]);
                }
                self.log.say(ChatLine::Said {
                    name: danmaku.name,
                    text: danmaku.text,
                    medal: danmaku.medal,
                    own,
                });
            }
            LiveEvent::SuperChat(chat) => {
                self.log.say(ChatLine::Said {
                    name: chat.name.clone(),
                    text: chat.text.clone(),
                    medal: None,
                    own: false,
                });
                self.log.super_chat(chat);
            }
            LiveEvent::Gift {
                name, gift, count, ..
            }
            | LiveEvent::Guard { name, gift, count } => {
                self.log.say(ChatLine::Gift { name, gift, count });
            }
            LiveEvent::Watched(text) => self.log.watched(text),
            LiveEvent::Started => {
                self.log
                    .say(ChatLine::Notice(tr!("bilibili.live.started").to_string()));
            }
            LiveEvent::Ended => {
                self.log
                    .say(ChatLine::Notice(tr!("bilibili.live.ended").to_string()));
                self.status = Status::Offline;
                self.seen.changed();
            }
            LiveEvent::Retitled(title) => {
                if let Subject::Live { title: known, .. } = &mut self.subject {
                    known.clone_from(&title);
                    self.seen.changed();
                }
            }
            LiveEvent::Warning(text) => self.log.say(ChatLine::Notice(text)),
            LiveEvent::Joined
            | LiveEvent::Online(_)
            | LiveEvent::Likes(_)
            | LiveEvent::Popularity(_) => {}
        }
    }

    pub(crate) fn segment_failed(&mut self, segment: u32) {
        self.segments.remove(&segment);
        self.failed_segments.insert(segment, Instant::now());
    }

    pub(crate) fn wanted_segment(&self) -> Option<u32> {
        if self.is_live() || self.cid().is_none() {
            return None;
        }
        let position = self.position();
        let current = bilibili_api::danmaku::segment_of(position);
        let ahead = bilibili_api::danmaku::segment_of(position + SEGMENT_AHEAD);
        let last = self.duration().map_or(u32::MAX, |duration| {
            bilibili_api::danmaku::segment_of(duration)
        });
        [current, ahead]
            .into_iter()
            .filter(|segment| *segment <= last)
            .find(|segment| {
                !self.segments.contains(segment)
                    && self
                        .failed_segments
                        .get(segment)
                        .is_none_or(|failed| failed.elapsed() >= SEGMENT_RETRY)
            })
    }

    pub(crate) fn heartbeat_due(&mut self) -> Option<u64> {
        if self.is_live() || !self.is_playing() || self.last_beat.elapsed() < HEARTBEAT_EVERY {
            return None;
        }
        self.last_beat = Instant::now();
        Some(self.position().as_secs())
    }

    pub(crate) fn finish(&mut self) {
        if let Some(movie) = self.movie.take() {
            movie.pause();
        }
    }

    pub(crate) fn halt(&self) {
        if let Some(movie) = &self.movie {
            movie.pause();
            if !self.is_live() && !self.is_stale() {
                movie.seek(Duration::ZERO);
            }
        }
    }

    pub(crate) fn audible(&self) -> f32 {
        match self.muted {
            true => 0.0,
            false => self.volume,
        }
    }

    pub(crate) fn controller(&self) -> Option<&VideoController> {
        self.seen.read();
        self.movie.as_ref().map(Movie::video)
    }

    pub(crate) fn is_playing(&self) -> bool {
        self.seen.read();
        self.movie.as_ref().is_some_and(Movie::is_playing)
    }

    pub(crate) fn is_mounted(&self) -> bool {
        self.movie.is_some()
    }

    pub(crate) fn is_buffering(&self) -> bool {
        self.seen.read();
        self.status == Status::Resolving || self.movie.as_ref().is_some_and(Movie::is_buffering)
    }

    pub(crate) fn failure(&self) -> Option<String> {
        self.seen.read();
        if let Status::Failed(reason) = &self.status {
            return Some(reason.clone());
        }
        let movie = self.movie.as_ref()?;
        (movie.picture() == VideoState::Failed).then(|| {
            movie
                .video()
                .error()
                .unwrap_or_else(|| tr!("bilibili.player.failed").to_string())
        })
    }

    pub(crate) fn clock(&self) -> Option<Clock> {
        Some(Clock {
            movie: self.movie.clone()?,
            clock: Arc::clone(&self.clock),
        })
    }

    pub(crate) fn position(&self) -> Duration {
        self.movie
            .as_ref()
            .map_or_else(|| self.pending.unwrap_or_default(), Movie::position)
    }

    pub(crate) fn duration(&self) -> Option<Duration> {
        self.seen.read();
        self.movie.as_ref().and_then(Movie::duration).or_else(|| {
            self.info
                .as_ref()
                .map(|info| info.duration)
                .filter(|duration| !duration.is_zero())
        })
    }

    pub(crate) fn volume(&self) -> f32 {
        self.volume
    }

    pub(crate) fn is_muted(&self) -> bool {
        self.muted || self.volume <= 0.0
    }

    pub(crate) fn play_pause(&mut self) {
        if let Some(movie) = &self.movie {
            match movie.is_playing() {
                true => movie.pause(),
                false => movie.play(),
            }
        }
    }

    pub(crate) fn seek(&mut self, at: Duration) {
        match &self.movie {
            Some(movie) => movie.seek(at),
            None => self.pending = Some(at),
        }
        self.clock.changed();
    }

    pub(crate) fn skip_target(&self, seconds: f32) -> Duration {
        let target = Duration::from_secs_f32((self.position().as_secs_f32() + seconds).max(0.0));
        self.duration()
            .map_or(target, |duration| target.min(duration))
    }

    pub(crate) fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
        self.muted = false;
        if let Some(movie) = &self.movie {
            movie.set_volume(self.audible());
        }
    }

    pub(crate) fn nudge_volume(&mut self, up: bool) {
        let step = if up { STEP_VOLUME } else { -STEP_VOLUME };
        self.set_volume(self.volume + step);
    }

    pub(crate) fn toggle_mute(&mut self) {
        self.muted = !self.muted;
        if let Some(movie) = &self.movie {
            movie.set_volume(self.audible());
        }
    }

    pub(crate) fn tiers(&self) -> Vec<u32> {
        self.info
            .as_ref()
            .map(|info| info.tiers())
            .unwrap_or_default()
    }

    pub(crate) fn playing_tier(&self, preferences: &Preferences) -> Option<u32> {
        let info = self.info.as_ref()?;
        Some(
            info.pick(
                self.ceiling,
                &preferences.choices.codec.order(),
                Sound::Standard,
            )?
            .video
            .qn,
        )
    }

    pub(crate) fn is_stale(&self) -> bool {
        self.info.as_ref().is_some_and(|info| info.is_stale())
    }

    pub(crate) fn subtitle(&self) -> Option<Arc<Subtitle>> {
        self.shown.as_ref()?.1.clone()
    }
}

fn kind(mode: Mode) -> Kind {
    match mode {
        Mode::Bottom => Kind::Bottom,
        Mode::Top => Kind::Top,
        Mode::Reverse => Kind::Reverse,
        Mode::Scroll | Mode::Advanced | Mode::Code | Mode::Bas => Kind::Scroll,
    }
}
