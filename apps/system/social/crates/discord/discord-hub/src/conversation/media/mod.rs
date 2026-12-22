pub mod pictures;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use discord_core::{Attachment, AttachmentKind};
use futures_channel::mpsc;
use rikka_app::prelude::*;
use rikka_audio::{PlayParams, PlaybackEvent, Track as Sound};
use rikka_dialog::{Chooser, ChooserResponse};
use rikka_dirs::UserDirs;
use rikka_format::{numbered_names, safe_file_name};
use rikka_movie::{Movie, MovieEvent};
use rikka_net::DiskCache;
use social_kit::ViewId;
use social_playback::{Art, Clip, Contender, Order, Track};
use social_surface::Opener;

use crate::chat::Chat;
use crate::surface::SERVICE;

pub use pictures::frames;

const LISTENING: &str = "discord-media-playback";
const UNNAMED: &str = "download";
const ART: u32 = 512;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub caption: String,
    pub folder: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Heard {
    Moved,
    Changed,
    Over,
}

#[derive(State)]
pub struct Media {
    #[untracked]
    opener: Opener,
    #[untracked]
    movie: Option<Movie>,
    #[untracked]
    sound: Option<Sound>,
    #[untracked]
    resumed: Instant,
    playing: Tracked<Option<Attachment>>,
    pub paused: Tracked<bool>,
    pub fetching: Tracked<Option<String>>,
    pub revealed: Tracked<HashSet<String>>,
    pub notice: Tracked<Option<Notice>>,
    pub clock: Revision,
}

impl Media {
    pub(crate) fn new(opener: Opener) -> Media {
        Media {
            opener,
            movie: None,
            sound: None,
            resumed: Instant::now(),
            playing: Tracked::new(None),
            paused: Tracked::new(false),
            fetching: Tracked::new(None),
            revealed: Tracked::new(HashSet::new()),
            notice: Tracked::new(None),
            clock: Revision::new(),
        }
    }

    fn announce(&self) {
        self.opener.playback_changed(SERVICE.slug);
    }

    pub(crate) fn contender(&self, view: ViewId) -> Option<Contender<ViewId>> {
        self.playing.is_some().then(|| Contender {
            view,
            playing: !*self.paused,
            resumed: self.resumed,
        })
    }

    pub(crate) fn clip(&self) -> Option<Clip> {
        let attachment = self.playing.as_ref()?;
        let (position, duration) = self.timing();
        let known = match attachment.kind {
            AttachmentKind::Audio { millis } => millis.map(Duration::from_millis),
            _ => None,
        };
        Some(Clip {
            track: Track {
                id: format!("{}:{}", SERVICE.slug, attachment.id),
                title: attachment.name.clone(),
                length: duration.or(known),
                art: attachment
                    .preview
                    .as_ref()
                    .filter(|_| !attachment.spoiler)
                    .map(|preview| Art::Web(preview.url_for_size(ART))),
                url: Some(attachment.url.clone()),
                ..Track::default()
            },
            playing: !*self.paused,
            ready: true,
            position,
            volume: match (&self.movie, &self.sound) {
                (Some(movie), _) => movie.volume(),
                (None, Some(sound)) => sound.volume(),
                (None, None) => 1.0,
            },
            next: false,
            previous: false,
        })
    }

    pub(crate) fn steer(&mut self, order: Order) {
        match order {
            Order::Toggle => self.toggle_pause(),
            Order::Stop => {
                if !*self.paused {
                    self.toggle_pause();
                }
                self.seek(Duration::ZERO);
            }
            Order::SeekTo(at) => self.seek(at),
            Order::SetVolume(volume) => {
                if let Some(movie) = &self.movie {
                    movie.set_volume(volume);
                }
                if let Some(sound) = &self.sound {
                    sound.set_volume(volume);
                }
            }
            Order::Next | Order::Previous => {}
        }
    }

    fn seek(&mut self, at: Duration) {
        if let Some(movie) = &self.movie {
            movie.seek(at);
        }
        if let Some(sound) = &self.sound {
            sound.seek(at);
        }
        self.clock.changed();
    }

    pub fn is_playing(&self, attachment: &str) -> bool {
        self.playing
            .as_ref()
            .is_some_and(|playing| playing.id == attachment)
    }

    pub fn is_paused(&self) -> bool {
        *self.paused
    }

    pub fn fetching(&self) -> Option<&str> {
        self.fetching.as_deref()
    }

    pub fn video(&self) -> Option<&VideoController> {
        self.movie.as_ref().map(Movie::video)
    }

    pub fn progress(&self) -> (Duration, Option<Duration>) {
        self.clock.read();
        self.timing()
    }

    fn timing(&self) -> (Duration, Option<Duration>) {
        match (&self.movie, &self.sound) {
            (Some(movie), _) => (movie.position(), movie.duration()),
            (None, Some(sound)) => (sound.position(), sound.duration()),
            (None, None) => (Duration::ZERO, None),
        }
    }

    pub fn is_revealed(&self, attachment: &str) -> bool {
        self.revealed.contains(attachment)
    }

    pub fn reveal(&mut self, attachment: &str) {
        if !self.revealed.contains(attachment) {
            self.revealed.insert(attachment.to_owned());
        }
    }

    pub fn notice(&self) -> Option<&Notice> {
        self.notice.as_ref()
    }

    pub fn dismiss(&mut self) {
        self.notice.set(None);
    }

    pub fn show_notice(&mut self, caption: String) {
        self.notice.set(Some(Notice {
            caption,
            folder: None,
        }));
    }

    pub fn toggle_pause(&mut self) {
        let paused = !*self.paused;
        if let Some(movie) = &self.movie {
            match paused {
                true => movie.pause(),
                false => movie.play(),
            }
        }
        if let Some(sound) = &mut self.sound {
            match paused {
                true => sound.pause(),
                false => sound.play(),
            }
        }
        if !paused {
            self.resumed = Instant::now();
        }
        self.paused.set(paused);
        self.announce();
    }

    pub fn stop(&mut self) {
        if let Some(sound) = self.sound.take() {
            sound.pause();
        }
        if let Some(movie) = self.movie.take() {
            movie.pause();
        }
        if self.playing.is_some() {
            self.playing.set(None);
            cancel(LISTENING);
            self.announce();
        }
        self.paused.set(false);
        self.fetching.set(None);
    }

    fn heard(&mut self, heard: Heard) {
        let failed = self
            .movie
            .as_ref()
            .is_some_and(|movie| movie.picture() == VideoState::Failed);
        match heard {
            Heard::Over => self.stop(),
            Heard::Changed if failed => self.stop(),
            Heard::Changed => {
                self.clock.changed();
                self.announce();
            }
            Heard::Moved => self.clock.changed(),
        }
    }

    fn start(&mut self, attachment: Attachment, path: &Path) {
        self.stop();
        let (told, heard) = mpsc::unbounded();
        let tell = move |heard: Heard| {
            if told.unbounded_send(heard).is_err() {
                tracing::debug!("the conversation stopped listening to its media");
            }
        };
        if matches!(attachment.kind, AttachmentKind::Video { .. }) {
            let movie = Movie::open(path);
            movie.on_change(move |event| match event {
                MovieEvent::Changed => tell(Heard::Changed),
                MovieEvent::Ended => tell(Heard::Over),
                MovieEvent::Progressed => {}
            });
            movie.play();
            self.movie = Some(movie);
        } else {
            match Sound::stream(path, PlayParams::new()) {
                Ok(mut sound) => {
                    sound.on_change(move |event| match event {
                        PlaybackEvent::Progressed => tell(Heard::Moved),
                        PlaybackEvent::Waiting | PlaybackEvent::Buffered => tell(Heard::Changed),
                        PlaybackEvent::Finished => tell(Heard::Over),
                    });
                    sound.play();
                    self.sound = Some(sound);
                }
                Err(error) => {
                    self.notice.set(Some(Notice {
                        caption: error.to_string(),
                        folder: None,
                    }));
                    return;
                }
            }
        }
        self.playing.set(Some(attachment));
        self.resumed = Instant::now();
        self.announce();
        stream_keyed(LISTENING, heard, |media: &mut Media, heard: Heard| {
            media.heard(heard);
        });
    }
}

impl std::fmt::Debug for Media {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Media")
            .field("playing", &*self.playing)
            .finish_non_exhaustive()
    }
}

fn cached(url: &str, name: &str) -> Option<PathBuf> {
    static DISK_CACHE: OnceLock<Option<DiskCache>> = OnceLock::new();
    let extension = Path::new(name)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("bin");
    DISK_CACHE
        .get_or_init(|| crate::pictures::disk_cache_in("media"))
        .as_ref()
        .map(|disk_cache| disk_cache.path_for(url, extension))
}

fn claimed(folder: &Path, name: &str) -> Result<PathBuf, String> {
    let clean = safe_file_name(name).unwrap_or_else(|| UNNAMED.to_owned());
    let candidates = numbered_names(&clean).map(|candidate| folder.join(candidate));
    rikka_fs::create_unused(candidates)
        .map(|(path, _)| path)
        .map_err(|error| error.to_string())
}

fn fetch_download(url: String, folder: PathBuf, path: PathBuf) {
    let shown = path
        .file_name()
        .map(|file| file.to_string_lossy().into_owned())
        .unwrap_or_default();
    let placeholder = path.clone();
    spawn(
        async move {
            let fetched = fetch_to(url, path).await;
            if fetched.is_err() {
                let _ = std::fs::remove_file(&placeholder);
            }
            fetched
        },
        move |media: &mut Media, fetched: Result<PathBuf, String>| {
            let notice = match fetched {
                Ok(_) => Notice {
                    caption: tr!("discord.conversation.downloaded", name = shown.as_str())
                        .to_string(),
                    folder: Some(folder.clone()),
                },
                Err(caption) => Notice {
                    caption,
                    folder: None,
                },
            };
            media.notice.set(Some(notice));
        },
    );
}

async fn fetch_to(url: String, path: PathBuf) -> Result<PathBuf, String> {
    rikka_net::download_with(url, &path)
        .start()
        .await
        .map(|_| path)
        .map_err(|error| error.to_string())
}

impl Chat {
    pub fn play(&mut self, attachment: &Attachment) {
        let media = &mut self.conversation_mut().media;
        if media.is_playing(&attachment.id) {
            media.toggle_pause();
            return;
        }
        let Some(path) = cached(&attachment.url, &attachment.name) else {
            media.notice.set(Some(Notice {
                caption: tr!("discord.conversation.no-cache").to_string(),
                folder: None,
            }));
            return;
        };
        if path.exists() {
            media.start(attachment.clone(), &path);
            return;
        }
        media.stop();
        media.fetching.set(Some(attachment.id.clone()));
        let attachment = attachment.clone();
        spawn_keyed(
            "discord-media-fetch",
            fetch_to(attachment.url.clone(), path),
            move |media: &mut Media, fetched: Result<PathBuf, String>| {
                if media.fetching() != Some(attachment.id.as_str()) {
                    return;
                }
                media.fetching.set(None);
                match fetched {
                    Ok(path) => media.start(attachment.clone(), &path),
                    Err(caption) => media.notice.set(Some(Notice {
                        caption,
                        folder: None,
                    })),
                }
            },
        );
    }

    pub fn download(&mut self, url: &str, name: &str) {
        let url = url.to_owned();
        let name = name.to_owned();
        spawn_blocking(
            move || {
                let folder = UserDirs::load().downloads();
                claimed(&folder, &name).map(|path| (folder, path))
            },
            move |media: &mut Media, claimed: Result<(PathBuf, PathBuf), String>| match claimed {
                Ok((folder, path)) => fetch_download(url.clone(), folder, path),
                Err(caption) => media.notice.set(Some(Notice {
                    caption,
                    folder: None,
                })),
            },
        );
    }

    pub(crate) fn save_as(&mut self, url: &str, name: &str) {
        let url = url.to_owned();
        let name = name.to_owned();
        let parent = window_identifier();
        spawn_blocking(
            move || {
                Chooser::save(tr!("discord.conversation.save").to_string())
                    .parent(parent)
                    .current_name(name)
                    .run()
                    .map_err(|error| error.to_string())
            },
            move |chat: &mut Chat, chosen: Result<ChooserResponse, String>| match chosen {
                Ok(ChooserResponse::Files(paths)) => {
                    if let Some(path) = paths.into_iter().next() {
                        chat.save_to(&url, path);
                    }
                }
                Ok(ChooserResponse::Cancelled) => skip_view(),
                Err(caption) => chat.conversation_mut().media.notice.set(Some(Notice {
                    caption,
                    folder: None,
                })),
            },
        );
    }

    fn save_to(&mut self, url: &str, path: PathBuf) {
        let folder = path.parent().map(Path::to_path_buf);
        let shown = path
            .file_name()
            .map(|file| file.to_string_lossy().into_owned())
            .unwrap_or_default();
        spawn(
            fetch_to(url.to_owned(), path),
            move |media: &mut Media, fetched: Result<PathBuf, String>| {
                let notice = match fetched {
                    Ok(_) => Notice {
                        caption: tr!("discord.conversation.downloaded", name = shown.as_str())
                            .to_string(),
                        folder: folder.clone(),
                    },
                    Err(caption) => Notice {
                        caption,
                        folder: None,
                    },
                };
                media.notice.set(Some(notice));
            },
        );
    }
}
