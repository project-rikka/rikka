use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use rikka_app::prelude::*;
use rikka_dirs::{UserDir, UserDirs};
use rikka_types::CancelToken;
use rikka_widgets::{column, row};
use social_download::{Entry, Queue, Status, report_steps};
use youtube_api::{Video, VideoId};
use youtube_download::Plan;

use crate::cards::thumbnail;
use crate::tube::Tube;

const FOLDER: &str = "YouTube";
const THUMB: f32 = 200.0;

pub(crate) fn has(downloads: &Queue<Video>, video: &VideoId) -> bool {
    downloads.entries().iter().any(|entry| {
        &entry.subject.id == video && !matches!(entry.status, Status::Failed(_) | Status::Cancelled)
    })
}

fn videos_folder() -> Option<&'static Path> {
    static FOLDER_OF_VIDEOS: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOLDER_OF_VIDEOS
        .get_or_init(|| {
            UserDirs::load()
                .path(UserDir::Videos)
                .map(|videos| videos.join(FOLDER))
        })
        .as_deref()
}

impl Tube {
    fn download_folder(&self) -> PathBuf {
        self.preferences.downloads().unwrap_or_else(|| {
            videos_folder()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| self.folders.state.join("downloads"))
        })
    }

    pub(crate) fn download(&mut self, video: Video) {
        let (id, cancel) = self.downloads.begin(video.clone());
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
        let Some(video) = self.downloads.start_saving(id).cloned() else {
            return;
        };
        let folder = self.download_folder();
        let (progress, fractions) = futures_channel::mpsc::unbounded::<f32>();
        stream_keyed(
            ("youtube-download", id),
            fractions,
            move |tube: &mut Tube, fraction: f32| tube.downloads.advance(id, fraction),
        );
        spawn_blocking(
            move || {
                youtube_download::save(
                    &plan,
                    &video,
                    &folder,
                    &cancel,
                    report_steps(|fraction| {
                        if progress.unbounded_send(fraction).is_err() {
                            tracing::debug!("the window closed during a download");
                        }
                    }),
                )
            },
            move |tube: &mut Tube, saved: Result<PathBuf, youtube_download::Error>| match saved {
                Ok(path) => {
                    let title = tube
                        .downloads
                        .get(id)
                        .map(|entry| entry.subject.title.clone());
                    tube.downloads.finish(id, path);
                    if let Some(title) = title {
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
        let Some(entry) = self.downloads.get(id) else {
            return;
        };
        match error {
            youtube_download::Error::Save(social_download::Error::Cancelled) => {
                self.downloads.cancel(id);
            }
            other => {
                tracing::warn!("download of {} failed: {other}", entry.subject.id);
                self.downloads.fail(id, other.to_string());
            }
        }
    }

    pub(crate) fn cancel_download(&mut self, id: u64) {
        self.downloads.cancel(id);
    }

    pub(crate) fn forget_download(&mut self, id: u64) {
        motion::reshape();
        self.downloads.forget(id);
    }
}

pub(crate) fn view(tube: &Tube) -> Element {
    let header = row! {
        text(tr!("youtube.downloads.title")).title().bold().grow(1.0);
        social_surface::downloads::open_folder_button(tube.download_folder());
    }
    .align_items(Align::Center)
    .fill_width();
    let items = tube.downloads.entries().to_vec();
    if items.is_empty() {
        return column! {
            header;
            status_page(MaterialSymbol::DOWNLOAD, tr!("youtube.downloads.empty")).grow(1.0);
        }
        .gap(Space::LOOSE)
        .padding(Inset::all(Space::WIDE))
        .fill()
        .any();
    }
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

fn line(entry: &Entry<Video>) -> Element {
    social_surface::downloads::line(
        entry,
        thumbnail(&entry.subject, THUMB),
        entry.subject.title.clone(),
        Tube::cancel_download,
        Tube::forget_download,
    )
}
