use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use rikka_app::prelude::*;
use rikka_movie::{Movie, MovieEvent};
use rikka_types::Locator;
use rikka_ui::Observers;
use youtube_api::{Chapter, Stretch, Tracker, Video, VideoId, Watch, YouTube};
use youtube_preferences::Preferences;
use youtube_sponsorblock::{Category, Segment, Segments, SponsorBlock};
use youtube_stream::{CaptionTrack, Captions, Streams};

use futures_channel::mpsc::UnboundedSender;

use crate::tube::{Heard, Tube};

const TICKING: &str = "youtube-tick";
const TICK: Duration = Duration::from_millis(250);
const REPORT_EVERY: Duration = Duration::from_secs(30);
const REMEMBER_EVERY: Duration = Duration::from_secs(10);
const SKIP_NOTICE: Duration = Duration::from_secs(4);
const STEP_VOLUME: f32 = 0.05;
const CLOCK_GRAIN_MS: u128 = 250;

#[derive(Clone, Debug)]
pub(crate) enum Status {
    Resolving,
    Ready,
    Failed(String),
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

#[derive(Clone, Debug)]
pub(crate) struct Shown {
    pub(crate) track: CaptionTrack,
    pub(crate) captions: Option<Arc<Captions>>,
}

#[derive(Clone, Debug)]
pub(crate) struct Skipped {
    pub(crate) category: Category,
    pub(crate) from: Duration,
    at: Instant,
}

pub(crate) struct Player {
    pub(crate) video: Video,
    pub(crate) status: Status,
    pub(crate) streams: Option<Arc<Streams>>,
    movie: Option<Movie>,
    seen: Arc<Observers>,
    clock: Arc<Observers>,
    pub(crate) ceiling: Option<u32>,
    pub(crate) voice: Option<String>,
    pub(crate) shown: Option<Shown>,
    pub(crate) segments: Segments,
    pub(crate) skipped: Option<Skipped>,
    pub(crate) chapters: Vec<Chapter>,
    volume: f32,
    muted: bool,
    pending: Option<Duration>,
    wants_captions: bool,
    caption_language: Option<String>,
    tracker: Option<Arc<Tracker>>,
    reported: Duration,
    last_report: Instant,
    last_remember: Instant,
    remember: bool,
}

impl std::fmt::Debug for Player {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Player")
            .field("video", &self.video.id)
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

impl Player {
    pub(crate) fn new(video: Video, resume: Option<Duration>, preferences: &Preferences) -> Player {
        Player {
            video,
            status: Status::Resolving,
            streams: None,
            movie: None,
            seen: Arc::new(Observers::new()),
            clock: Arc::new(Observers::new()),
            ceiling: preferences.quality().ceiling(),
            voice: None,
            shown: None,
            segments: Segments::default(),
            skipped: None,
            chapters: Vec::new(),
            volume: preferences.volume(),
            muted: false,
            pending: resume,
            wants_captions: preferences.captions(),
            caption_language: preferences.caption_language(),
            tracker: None,
            reported: resume.unwrap_or_default(),
            last_report: Instant::now(),
            last_remember: Instant::now(),
            remember: false,
        }
    }

    pub(crate) fn start_ticking() {
        every_keyed(TICKING, TICK, |tube: &mut Tube| tube.tick());
    }

    pub(crate) fn stop_ticking() {
        cancel(TICKING);
    }

    pub(crate) fn resolve(&mut self, youtube: &YouTube) {
        let tube = Arc::clone(youtube.innertube());
        let id = self.video.id.clone();
        let landing = id.clone();
        unscoped(|| {
            spawn_keyed(
                ("youtube-resolve", id.clone()),
                async move { youtube_stream::resolve(&tube, &id).await },
                move |tube: &mut Tube, streams: youtube_stream::Result<Streams>| {
                    let heard = tube.heard.clone();
                    let youtube = tube.youtube.clone();
                    if let Some(player) = tube.player_of(&landing) {
                        player.resolved(streams, &heard, &youtube);
                    }
                    tube.announce();
                },
            );
        });
    }

    fn resolved(
        &mut self,
        streams: youtube_stream::Result<Streams>,
        heard: &UnboundedSender<Heard>,
        youtube: &YouTube,
    ) {
        let streams = match streams {
            Ok(streams) if streams.video == self.video.id => streams,
            Ok(_) => return,
            Err(error) => {
                tracing::warn!("failed to resolve {}: {error}", self.video.id);
                self.status = Status::Failed(error.to_string());
                return;
            }
        };
        if self.video.title.is_empty() {
            self.video.title = streams.title.clone();
        }
        if self.video.length.is_none() {
            self.video.length = streams.length;
        }
        self.streams = Some(Arc::new(streams));
        let wanted = self
            .wants_captions
            .then(|| self.preferred_track())
            .flatten();
        self.status = Status::Ready;
        let at = self.pending.take().unwrap_or_default();
        self.mount(at, true, heard);
        if let Some(track) = wanted {
            self.show_track(track, youtube);
        }
    }

    pub(crate) fn preferred_track(&self) -> Option<CaptionTrack> {
        let wanted = self
            .caption_language
            .clone()
            .unwrap_or_else(|| Tube::locale().language);
        let tracks = &self.streams.as_ref()?.master.captions;
        tracks
            .iter()
            .find(|track| track.language == wanted && !track.automatic)
            .or_else(|| {
                tracks
                    .iter()
                    .find(|track| track.language.starts_with(&wanted))
            })
            .or_else(|| tracks.iter().find(|track| !track.automatic))
            .or(tracks.first())
            .cloned()
    }

    fn is_stale(&self) -> bool {
        self.streams
            .as_ref()
            .is_some_and(|streams| streams.is_stale())
    }

    pub(crate) fn halt(&self) {
        if let Some(movie) = &self.movie {
            movie.pause();
            if !self.is_live() && !self.is_stale() {
                movie.seek(Duration::ZERO);
            }
        }
    }

    pub(crate) fn refresh_if_stale(&mut self, at: Duration, youtube: &YouTube) -> bool {
        if !self.is_stale() {
            return false;
        }
        if let Some(movie) = self.movie.take() {
            movie.pause();
        }
        self.streams = None;
        self.pending = Some(at);
        self.status = Status::Resolving;
        self.seen.changed();
        self.resolve(youtube);
        true
    }

    fn mount(&mut self, at: Duration, playing: bool, heard: &UnboundedSender<Heard>) {
        let Some(streams) = self.streams.clone() else {
            return;
        };
        let Some(pick) = streams.master.pick(self.ceiling, self.voice.as_deref()) else {
            self.status = Status::Failed(tr!("youtube.player.no-stream").to_string());
            return;
        };
        let picture = Locator::remote(pick.picture.url.clone());
        let movie = match pick.sound {
            Some(sound) => Movie::with_soundtrack(picture, Locator::remote(sound.url.clone())),
            None => Movie::open(picture),
        };
        movie.set_volume(self.audible());
        movie.set_looping(self.video.is_short());
        let seen = Arc::clone(&self.seen);
        let clock = Arc::clone(&self.clock);
        let picture = movie.video().downgrade();
        let grain = AtomicU64::new(u64::MAX);
        let heard = heard.clone();
        let tell = move |event: Heard| {
            if heard.unbounded_send(event).is_err() {
                tracing::debug!("the window closed as a video played");
            }
        };
        movie.on_change(move |event| match event {
            MovieEvent::Progressed => {
                let Some(picture) = picture.upgrade() else {
                    return;
                };
                let step = (picture.position().as_millis() / CLOCK_GRAIN_MS) as u64;
                let before = grain.swap(step, Ordering::Relaxed);
                if before != step {
                    clock.changed();
                }
                if before != u64::MAX && step < before {
                    tell(Heard::Changed);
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
        if !at.is_zero() && !streams.live {
            movie.seek(at);
        }
        if playing {
            movie.play();
        }
        self.movie = Some(movie);
        self.seen.changed();
        self.clock.changed();
    }

    pub(crate) fn audible(&self) -> f32 {
        match self.muted {
            true => 0.0,
            false => self.volume,
        }
    }

    pub(crate) fn adopt(&mut self, watch: &Watch) {
        if self.video.title.is_empty() {
            self.video.title = watch.title.clone();
        }
        if self.video.channel.is_none() {
            self.video.channel = watch.owner.as_ref().map(|owner| owner.channel.clone());
        }
        self.chapters = watch.chapters.clone();
    }

    pub(crate) fn fetch_segments(&mut self, sponsorblock: &SponsorBlock) {
        let sponsorblock = sponsorblock.clone();
        let id = self.video.id.clone();
        let landing = id.clone();
        unscoped(|| {
            spawn_keyed(
                ("youtube-segments", id.clone()),
                async move { sponsorblock.segments(&id).await },
                move |tube: &mut Tube, segments: Result<Segments, youtube_sponsorblock::Error>| {
                    match segments {
                        Ok(segments) => {
                            if let Some(player) = tube.player_of(&landing) {
                                player.segments = segments;
                            }
                        }
                        Err(error) => {
                            tracing::debug!("no SponsorBlock segments: {error}");
                            skip_view();
                        }
                    }
                },
            );
        });
    }

    pub(crate) fn track(&mut self, youtube: &YouTube) {
        let youtube = youtube.clone();
        let id = self.video.id.clone();
        let landing = id.clone();
        let at = self.pending.unwrap_or_default();
        unscoped(|| {
            spawn_keyed(
                ("youtube-track", id.clone()),
                async move { youtube.track(&id, at).await },
                move |tube: &mut Tube, tracker: youtube_api::Result<Tracker>| {
                    skip_view();
                    match tracker {
                        Ok(tracker) => {
                            if let Some(player) = tube.player_of(&landing) {
                                player.tracker = Some(Arc::new(tracker));
                            }
                        }
                        Err(error) => tracing::warn!("failed to record watch history: {error}"),
                    }
                },
            );
        });
    }

    pub(crate) fn tick(&mut self, preferences: &Preferences, sponsorblock: &SponsorBlock) -> bool {
        let mut changed = false;
        if self
            .skipped
            .as_ref()
            .is_some_and(|skipped| skipped.at.elapsed() > SKIP_NOTICE)
        {
            self.skipped = None;
            changed = true;
        }
        let Some(movie) = &self.movie else {
            return changed;
        };
        if !movie.is_playing() {
            return changed;
        }
        let position = movie.position();
        let mut skips: Option<BTreeSet<Category>> = None;
        if let Some(segment) = self
            .segments
            .skippable_at(position, |category| {
                skips
                    .get_or_insert_with(|| preferences.skipped())
                    .contains(&category)
            })
            .cloned()
        {
            self.skip_segment(&segment, sponsorblock);
            changed = true;
        }
        if self.last_remember.elapsed() >= REMEMBER_EVERY {
            self.last_remember = Instant::now();
            self.remember = true;
        }
        if self.last_report.elapsed() >= REPORT_EVERY {
            self.report(false);
        }
        changed
    }

    fn skip_segment(&mut self, segment: &Segment, sponsorblock: &SponsorBlock) {
        let Some(movie) = &self.movie else {
            return;
        };
        movie.seek(segment.span.end);
        self.skipped = Some(Skipped {
            category: segment.category,
            from: segment.span.start,
            at: Instant::now(),
        });
        let sponsorblock = sponsorblock.clone();
        let segment = segment.clone();
        unscoped(|| {
            spawn(
                async move { sponsorblock.viewed(&segment).await },
                |_: &mut Tube, viewed: Result<(), youtube_sponsorblock::Error>| {
                    if let Err(error) = viewed {
                        tracing::debug!("failed to count a skipped segment: {error}");
                    }
                    skip_view();
                },
            );
        });
    }

    pub(crate) fn undo_skip(&mut self) {
        if let (Some(skipped), Some(movie)) = (self.skipped.take(), &self.movie) {
            movie.seek(skipped.from);
            self.segments = Segments::default();
        }
    }

    pub(crate) fn should_remember(&mut self) -> bool {
        std::mem::take(&mut self.remember)
    }

    fn report(&mut self, last: bool) {
        self.last_report = Instant::now();
        let (Some(tracker), Some(movie)) = (self.tracker.clone(), &self.movie) else {
            return;
        };
        let to = movie.position();
        let stretch = Stretch {
            from: self.reported.min(to),
            to,
            playing: movie.is_playing(),
            last,
        };
        self.reported = to;
        unscoped(|| {
            spawn(
                async move { tracker.watched(stretch).await },
                |_: &mut Tube, reported: youtube_api::Result<()>| {
                    if let Err(error) = reported {
                        tracing::debug!("failed to report watch time: {error}");
                    }
                    skip_view();
                },
            );
        });
    }

    pub(crate) fn finish(&mut self) {
        self.report(true);
        if let Some(movie) = self.movie.take() {
            movie.pause();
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

    pub(crate) fn is_resolving(&self) -> bool {
        matches!(self.status, Status::Resolving)
    }

    pub(crate) fn is_mounted(&self) -> bool {
        self.movie.is_some()
    }

    pub(crate) fn is_buffering(&self) -> bool {
        self.seen.read();
        self.movie.as_ref().is_some_and(Movie::is_buffering)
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
                .unwrap_or_else(|| tr!("youtube.player.failed").to_string())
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
        self.movie
            .as_ref()
            .and_then(Movie::duration)
            .or(self.video.length)
    }

    pub(crate) fn is_live(&self) -> bool {
        self.streams.as_ref().is_some_and(|streams| streams.live)
    }

    pub(crate) fn volume(&self) -> f32 {
        self.volume
    }

    pub(crate) fn is_muted(&self) -> bool {
        self.muted || self.volume <= 0.0
    }

    pub(crate) fn play_pause(&mut self) {
        let Some(movie) = &self.movie else {
            return;
        };
        match movie.is_playing() {
            true => movie.pause(),
            false => movie.play(),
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
        let position = self.position().as_secs_f32();
        let target = Duration::from_secs_f32((position + seconds).max(0.0));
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
        let step = match up {
            true => STEP_VOLUME,
            false => -STEP_VOLUME,
        };
        self.set_volume(self.volume + step);
    }

    pub(crate) fn toggle_mute(&mut self) {
        self.muted = !self.muted;
        if let Some(movie) = &self.movie {
            movie.set_volume(self.audible());
        }
    }

    pub(crate) fn tiers(&self) -> Vec<u32> {
        self.streams
            .as_ref()
            .map(|streams| streams.master.tiers())
            .unwrap_or_default()
    }

    pub(crate) fn playing_tier(&self) -> Option<u32> {
        let streams = self.streams.as_ref()?;
        Some(
            streams
                .master
                .pick(self.ceiling, self.voice.as_deref())?
                .picture
                .tier(),
        )
    }

    pub(crate) fn set_ceiling(&mut self, ceiling: Option<u32>, heard: &UnboundedSender<Heard>) {
        if self.ceiling == ceiling {
            return;
        }
        self.ceiling = ceiling;
        self.remount(heard);
    }

    pub(crate) fn voices(&self) -> Vec<String> {
        self.streams
            .as_ref()
            .map(|streams| {
                streams
                    .master
                    .voices()
                    .into_iter()
                    .map(|voice| voice.name.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    pub(crate) fn set_voice(&mut self, voice: Option<String>, heard: &UnboundedSender<Heard>) {
        if self.voice == voice {
            return;
        }
        self.voice = voice;
        self.remount(heard);
    }

    fn remount(&mut self, heard: &UnboundedSender<Heard>) {
        let at = self.position();
        let playing = self.is_playing();
        if let Some(movie) = self.movie.take() {
            movie.pause();
        }
        self.mount(at, playing, heard);
    }

    pub(crate) fn tracks(&self) -> Vec<CaptionTrack> {
        self.streams
            .as_ref()
            .map(|streams| streams.master.captions.clone())
            .unwrap_or_default()
    }

    pub(crate) fn hide_captions(&mut self) {
        self.shown = None;
        let key = ("youtube-captions", self.video.id.clone());
        unscoped(|| cancel(key));
    }

    pub(crate) fn show_track(&mut self, track: CaptionTrack, youtube: &YouTube) {
        self.caption_language = Some(track.language.clone());
        self.shown = Some(Shown {
            track: track.clone(),
            captions: None,
        });
        let id = self.video.id.clone();
        let landing = id.clone();
        let innertube = Arc::clone(youtube.innertube());
        unscoped(|| {
            spawn_keyed(
                ("youtube-captions", id),
                async move { youtube_stream::captions(&innertube, &track).await },
                move |tube: &mut Tube, captions: youtube_stream::Result<Captions>| {
                    let Some(player) = tube.player_of(&landing) else {
                        return;
                    };
                    match captions {
                        Ok(captions) => {
                            if let Some(shown) = player.shown.as_mut() {
                                shown.captions = Some(Arc::new(captions));
                            }
                        }
                        Err(error) => {
                            tracing::warn!("failed to load captions: {error}");
                            player.shown = None;
                        }
                    }
                },
            );
        });
    }

    pub(crate) fn captions(&self) -> Option<Arc<Captions>> {
        self.shown.as_ref()?.captions.clone()
    }
}

impl Tube {
    pub(crate) fn player_of(&mut self, video: &VideoId) -> Option<&mut Player> {
        self.player
            .as_mut()
            .filter(|player| &player.video.id == video)
    }
}
