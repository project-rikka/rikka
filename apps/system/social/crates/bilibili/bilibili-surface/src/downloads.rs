use std::path::PathBuf;

use bilibili_api::{Bvid, Cid};
use bilibili_client::DownloadPlan;
use rikka_app::prelude::*;
use rikka_types::CancelToken;
use rikka_widgets::{column, row};

use crate::hub::Bili;
use crate::pictures;

const THUMB: f32 = 200.0;
const GRAIN: f32 = 0.005;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum DownloadState {
    Preparing,
    Saving(f32),
    Saved(PathBuf),
    Failed(String),
    Cancelled,
}

#[derive(Clone, Debug)]
pub(crate) struct Download {
    pub(crate) id: u64,
    pub(crate) bvid: Bvid,
    pub(crate) part: Option<u32>,
    pub(crate) title: String,
    pub(crate) cover: String,
    pub(crate) state: DownloadState,
    cancel: CancelToken,
}

impl PartialEq for Download {
    fn eq(&self, other: &Download) -> bool {
        self.id == other.id && self.state == other.state
    }
}

impl Download {
    fn is_active(&self) -> bool {
        matches!(
            self.state,
            DownloadState::Preparing | DownloadState::Saving(_)
        )
    }
}

#[derive(State, Debug, Default)]
pub(crate) struct Downloads {
    pub(crate) items: Tracked<Vec<Download>>,
    #[untracked]
    next: u64,
}

impl Downloads {
    fn change(&mut self, id: u64, change: impl FnOnce(&mut Download)) {
        if let Some(download) = self.items.iter_mut().find(|download| download.id == id) {
            change(download);
        }
    }

    fn state(&self, id: u64) -> Option<&DownloadState> {
        self.items
            .iter()
            .find(|download| download.id == id)
            .map(|download| &download.state)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Wanted {
    pub(crate) bvid: Bvid,
    pub(crate) cid: Cid,
    pub(crate) part: Option<u32>,
    pub(crate) title: String,
    pub(crate) cover: String,
}

impl Bili {
    pub(crate) fn download(&mut self, wanted: Wanted) {
        let id = self.downloads.next;
        self.downloads.next += 1;
        let cancel = CancelToken::new();
        self.downloads.items.insert(
            0,
            Download {
                id,
                bvid: wanted.bvid.clone(),
                part: wanted.part,
                title: wanted.title.clone(),
                cover: wanted.cover,
                state: DownloadState::Preparing,
                cancel: cancel.clone(),
            },
        );
        self.tell(tr!("bilibili.downloads.started", title = wanted.title.as_str()).to_string());
        let client = self.client();
        let ceiling = self.preferences.choices.ceiling;
        let order = self.preferences.choices.codec.order();
        let (bvid, cid) = (wanted.bvid, wanted.cid);
        unscoped(|| {
            spawn(
                async move { client.plan_download(&bvid, cid, ceiling, &order).await },
                move |bili: &mut Bili, plan: bilibili_api::Result<DownloadPlan>| match plan {
                    Ok(plan) => bili.save_download(id, plan, cancel.clone()),
                    Err(error) => bili.download_failed(id, error.to_string()),
                },
            );
        });
    }

    fn save_download(&mut self, id: u64, plan: DownloadPlan, cancel: CancelToken) {
        if cancel.is_cancelled() {
            self.downloads
                .change(id, |download| download.state = DownloadState::Cancelled);
            return;
        }
        let Some(download) = self
            .downloads
            .items
            .iter()
            .find(|download| download.id == id)
            .cloned()
        else {
            return;
        };
        self.downloads
            .change(id, |download| download.state = DownloadState::Saving(0.0));
        let folder = self.preferences.folder();
        let (progress, fractions) = futures_channel::mpsc::unbounded::<f32>();
        stream_keyed(
            ("bilibili-download", id),
            fractions,
            move |bili: &mut Bili, fraction: f32| {
                if bili
                    .downloads
                    .state(id)
                    .is_some_and(|state| matches!(state, DownloadState::Saving(_)))
                {
                    bili.downloads.change(id, |download| {
                        download.state = DownloadState::Saving(fraction)
                    });
                }
            },
        );
        spawn_blocking(
            move || {
                let mut shown = 0.0;
                bilibili_client::save_download(
                    &plan,
                    &download.title,
                    &download.bvid,
                    download.part,
                    &folder,
                    &cancel,
                    |fraction| {
                        if fraction - shown >= GRAIN {
                            shown = fraction;
                            if progress.unbounded_send(fraction).is_err() {
                                tracing::debug!("the window closed during a bilibili download");
                            }
                        }
                    },
                )
            },
            move |bili: &mut Bili, saved: Result<PathBuf, social_download::Error>| match saved {
                Ok(path) => bili
                    .downloads
                    .change(id, |download| download.state = DownloadState::Saved(path)),
                Err(social_download::Error::Cancelled) => {
                    bili.downloads
                        .change(id, |download| download.state = DownloadState::Cancelled);
                }
                Err(error) => bili.download_failed(id, error.to_string()),
            },
        );
    }

    fn download_failed(&mut self, id: u64, reason: String) {
        tracing::warn!("bilibili download failed: {reason}");
        self.downloads.change(id, |download| {
            download.state = DownloadState::Failed(reason)
        });
    }

    pub(crate) fn cancel_download(&mut self, id: u64) {
        self.downloads.change(id, |download| {
            download.cancel.cancel();
            download.state = DownloadState::Cancelled;
        });
    }

    pub(crate) fn forget_download(&mut self, id: u64) {
        motion::reshape();
        self.downloads
            .items
            .retain(|download| download.id != id || download.is_active());
    }

    pub(crate) fn active_downloads(&self) -> usize {
        self.downloads
            .items
            .iter()
            .filter(|download| download.is_active())
            .count()
    }

    pub(crate) fn closing_downloads(&mut self) {
        for download in self.downloads.items.iter() {
            if download.is_active() {
                download.cancel.cancel();
            }
        }
    }
}

pub(crate) fn view(bili: &Bili) -> Element {
    let folder = bili.preferences.folder();
    let opened = folder.clone();
    let open_folder = button(
        row! {
            icon(MaterialSymbol::FOLDER_OPEN).extent(Length::px(18.0));
            text(tr!("bilibili.downloads.open-folder")).label();
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center),
    )
    .secondary()
    .on_press(move || {
        let opened = std::fs::create_dir_all(&opened)
            .map_err(|error| error.to_string())
            .and_then(|()| {
                rikka_open::open(&opened.to_string_lossy()).map_err(|error| error.to_string())
            });
        if let Err(error) = opened {
            tracing::warn!("failed to open the bilibili downloads folder: {error}");
        }
        skip_view();
    });
    let items = bili.downloads.items.clone();
    let body = match items.is_empty() {
        true => status_page(MaterialSymbol::DOWNLOAD, tr!("bilibili.downloads.empty"))
            .fill()
            .any(),
        false => {
            let count = items.len();
            lazy_column(count, move |slot| line(&items[slot.index]))
                .estimate(THUMB * 9.0 / 16.0 + 16.0)
                .gap(Space::NORMAL)
                .padding(Inset::all(Space::LOOSE))
                .place(&bili.here().page_place)
                .shows("bilibili-downloads")
                .fill()
                .any()
        }
    };
    crate::pages::framed(
        bili,
        tr!("bilibili.nav.downloads"),
        Some(open_folder.any()),
        None,
        body,
    )
}

fn line(download: &Download) -> Element {
    let id = download.id;
    let status: Element = match &download.state {
        DownloadState::Preparing => text(tr!("bilibili.downloads.preparing"))
            .caption()
            .muted()
            .any(),
        DownloadState::Saving(fraction) => column! {
            progress(*fraction).fill_width();
            text(format!("{:.0}%", fraction * 100.0)).caption().muted().tabular();
        }
        .gap(Space::HAIR)
        .fill_width()
        .any(),
        DownloadState::Saved(path) => text(path.display().to_string()).caption().muted().any(),
        DownloadState::Failed(reason) => text(reason.clone()).caption().danger().any(),
        DownloadState::Cancelled => text(tr!("bilibili.downloads.cancelled"))
            .caption()
            .muted()
            .any(),
    };
    let close = || {
        button(icon(MaterialSymbol::CLOSE).extent(Length::px(18.0)))
            .ghost()
            .icon_only()
            .on_press(move |bili: &mut Bili| bili.forget_download(id))
            .tooltip(tr!("bilibili.downloads.remove"))
    };
    let action: Element = match &download.state {
        DownloadState::Preparing | DownloadState::Saving(_) => button(text(tr!("bilibili.cancel")))
            .secondary()
            .on_press(move |bili: &mut Bili| bili.cancel_download(id))
            .any(),
        DownloadState::Saved(path) => {
            let file = path.clone();
            row! {
                button(text(tr!("bilibili.downloads.play")))
                    .primary()
                    .on_press(move || {
                        if let Err(error) = rikka_open::open(&file.to_string_lossy()) {
                            tracing::warn!("failed to open {}: {error}", file.display());
                        }
                        skip_view();
                    });
                close();
            }
            .gap(Space::TIGHT)
            .any()
        }
        DownloadState::Failed(_) | DownloadState::Cancelled => close().any(),
    };
    let title = match download.part.filter(|part| *part > 1) {
        Some(part) => format!("{} · P{part}", download.title),
        None => download.title.clone(),
    };
    row! {
        pictures::cover(&download.cover, THUMB, 8.0);
        column! {
            text(title).label().semibold();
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
