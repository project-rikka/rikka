use std::path::PathBuf;

use rikka_app::prelude::*;
use rikka_dirs::{UserDir, UserDirs};
use rikka_types::CancelToken;
use rikka_widgets::{column, row};
use youtube_api::{Video, VideoId};
use youtube_download::Plan;

use crate::cards::thumbnail;
use crate::tube::Tube;

const FOLDER: &str = "YouTube";
const THUMB: f32 = 200.0;
const GRAIN: f32 = 0.005;

#[derive(Clone, Debug)]
pub(crate) enum State {
    Preparing,
    Saving(f32),
    Saved(PathBuf),
    Failed(String),
    Cancelled,
}

#[derive(Clone, Debug)]
pub(crate) struct Download {
    pub(crate) id: u64,
    pub(crate) video: Video,
    pub(crate) state: State,
    cancel: CancelToken,
}

impl Download {
    fn is_active(&self) -> bool {
        matches!(self.state, State::Preparing | State::Saving(_))
    }
}

#[derive(Debug, Default)]
pub(crate) struct Downloads {
    pub(crate) items: Vec<Download>,
    next: u64,
}

impl Downloads {
    pub(crate) fn has(&self, video: &VideoId) -> bool {
        self.items.iter().any(|download| {
            &download.video.id == video
                && !matches!(download.state, State::Failed(_) | State::Cancelled)
        })
    }

    pub(crate) fn active(&self) -> usize {
        self.items
            .iter()
            .filter(|download| download.is_active())
            .count()
    }

    fn get(&mut self, id: u64) -> Option<&mut Download> {
        self.items.iter_mut().find(|download| download.id == id)
    }
}

impl Tube {
    fn download_folder(&self) -> PathBuf {
        self.preferences.downloads().unwrap_or_else(|| {
            UserDirs::load()
                .path(UserDir::Videos)
                .map(|videos| videos.join(FOLDER))
                .unwrap_or_else(|| self.folders.state.join("downloads"))
        })
    }

    pub(crate) fn download(&mut self, video: Video) {
        let id = self.downloads.next;
        self.downloads.next += 1;
        let cancel = CancelToken::new();
        self.downloads.items.insert(
            0,
            Download {
                id,
                video: video.clone(),
                state: State::Preparing,
                cancel: cancel.clone(),
            },
        );
        self.notify(tr!("youtube.downloads.started", title = video.title.as_str()).to_string());
        let ceiling = self.preferences.quality().ceiling();
        let tube = std::sync::Arc::clone(self.youtube.innertube());
        let wanted = video.clone();
        unscoped(|| {
            spawn(
                async move { youtube_download::plan(&tube, &wanted, ceiling).await },
                move |tube: &mut Tube, plan: Result<Plan, youtube_download::Error>| match plan {
                    Ok(plan) => tube.save(id, plan, cancel.clone()),
                    Err(error) => tube.download_failed(id, error),
                },
            );
        });
    }

    fn save(&mut self, id: u64, plan: Plan, cancel: CancelToken) {
        let Some(download) = self.downloads.get(id) else {
            return;
        };
        if cancel.is_cancelled() {
            download.state = State::Cancelled;
            return;
        }
        download.state = State::Saving(0.0);
        let video = download.video.clone();
        let folder = self.download_folder();
        let (progress, fractions) = futures_channel::mpsc::unbounded::<f32>();
        stream_keyed(
            ("youtube-download", id),
            fractions,
            move |tube: &mut Tube, fraction: f32| {
                if let Some(download) = tube.downloads.get(id) {
                    download.state = State::Saving(fraction);
                }
            },
        );
        spawn_blocking(
            move || {
                let mut shown = 0.0;
                youtube_download::save(&plan, &video, &folder, &cancel, |fraction| {
                    if fraction - shown >= GRAIN {
                        shown = fraction;
                        if progress.unbounded_send(fraction).is_err() {
                            tracing::debug!("the window closed during a download");
                        }
                    }
                })
            },
            move |tube: &mut Tube, saved: Result<PathBuf, youtube_download::Error>| match saved {
                Ok(path) => {
                    if let Some(download) = tube.downloads.get(id) {
                        download.state = State::Saved(path);
                        let title = download.video.title.clone();
                        tube.notify(
                            tr!("youtube.downloads.saved", title = title.as_str()).to_string(),
                        );
                    }
                }
                Err(error) => tube.download_failed(id, error),
            },
        );
    }

    fn download_failed(&mut self, id: u64, error: youtube_download::Error) {
        let Some(download) = self.downloads.get(id) else {
            return;
        };
        download.state = match error {
            youtube_download::Error::Save(social_download::Error::Cancelled) => State::Cancelled,
            other => {
                tracing::warn!("download of {} failed: {other}", download.video.id);
                State::Failed(other.to_string())
            }
        };
    }

    pub(crate) fn cancel_download(&mut self, id: u64) {
        if let Some(download) = self.downloads.get(id) {
            download.cancel.cancel();
            download.state = State::Cancelled;
        }
    }

    pub(crate) fn forget_download(&mut self, id: u64) {
        motion::reshape();
        self.downloads
            .items
            .retain(|download| download.id != id || download.is_active());
    }
}

pub(crate) fn view(tube: &Tube) -> Element {
    let folder = tube.download_folder();
    let opened = folder.clone();
    let header = row! {
        text(tr!("youtube.downloads.title")).title().bold().grow(1.0);
        button(row! {
            icon(MaterialSymbol::FOLDER_OPEN).extent(Length::px(18.0));
            text(tr!("youtube.downloads.open-folder")).label();
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center))
        .secondary()
        .on_press(move || {
            if let Err(error) = std::fs::create_dir_all(&opened)
                .map_err(|error| error.to_string())
                .and_then(|()| rikka_open::open(&opened.to_string_lossy()).map_err(|error| error.to_string()))
            {
                tracing::warn!("failed to open the downloads folder: {error}");
            }
            skip_view();
        });
    }
    .align_items(Align::Center)
    .fill_width();
    if tube.downloads.items.is_empty() {
        return column! {
            header;
            status_page(MaterialSymbol::DOWNLOAD, tr!("youtube.downloads.empty")).grow(1.0);
        }
        .gap(Space::LOOSE)
        .padding(Inset::all(Space::WIDE))
        .fill()
        .any();
    }
    let items = tube.downloads.items.clone();
    let count = items.len();
    column! {
        header;
        lazy_column(count, move |slot| line(&items[slot.index]))
            .estimate(THUMB * 9.0 / 16.0 + 16.0)
            .gap(Space::NORMAL)
            .place(&tube.here().page_place)
            .shows("downloads")
            .grow(1.0)
            .fill_width();
    }
    .gap(Space::LOOSE)
    .padding(Inset::all(Space::WIDE))
    .fill()
    .any()
}

fn line(download: &Download) -> Element {
    let id = download.id;
    let status: Element = match &download.state {
        State::Preparing => text(tr!("youtube.downloads.preparing"))
            .caption()
            .muted()
            .any(),
        State::Saving(fraction) => column! {
            progress(*fraction).fill_width();
            text(format!("{:.0}%", fraction * 100.0)).caption().muted().tabular();
        }
        .gap(Space::HAIR)
        .fill_width()
        .any(),
        State::Saved(path) => text(path.display().to_string()).caption().muted().any(),
        State::Failed(reason) => text(reason.clone()).caption().danger().any(),
        State::Cancelled => text(tr!("youtube.downloads.cancelled"))
            .caption()
            .muted()
            .any(),
    };
    let action: Element = match &download.state {
        State::Preparing | State::Saving(_) => button(text(tr!("youtube.downloads.cancel")))
            .secondary()
            .on_press(move |tube: &mut Tube| tube.cancel_download(id))
            .any(),
        State::Saved(path) => {
            let file = path.clone();
            row! {
                button(text(tr!("youtube.downloads.play")))
                    .primary()
                    .on_press(move || {
                        if let Err(error) = rikka_open::open(&file.to_string_lossy()) {
                            tracing::warn!("failed to open {}: {error}", file.display());
                        }
                        skip_view();
                    });
                button(icon(MaterialSymbol::CLOSE).extent(Length::px(18.0)))
                    .ghost()
                    .icon_only()
                    .on_press(move |tube: &mut Tube| tube.forget_download(id));
            }
            .gap(Space::TIGHT)
            .any()
        }
        State::Failed(_) | State::Cancelled => {
            button(icon(MaterialSymbol::CLOSE).extent(Length::px(18.0)))
                .ghost()
                .icon_only()
                .on_press(move |tube: &mut Tube| tube.forget_download(id))
                .any()
        }
    };
    row! {
        thumbnail(&download.video, THUMB);
        column! {
            text(download.video.title.clone()).label().semibold();
            status;
        }
        .gap(Space::TIGHT)
        .grow(1.0)
        .min_width(0.0);
        action;
    }
    .gap(Space::NORMAL)
    .align_items(Align::Center)
    .fill_width()
    .any()
}
