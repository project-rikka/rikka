use std::path::PathBuf;

use bilibili_api::{Bvid, Cid};
use bilibili_client::DownloadPlan;
use rikka_app::prelude::*;
use rikka_types::CancelToken;
use social_download::{Entry, Queue, report_steps};

use crate::hub::Bili;
use crate::pictures;

const THUMB: f32 = 200.0;

#[derive(Clone, Debug)]
pub(crate) struct Saved {
    bvid: Bvid,
    part: Option<u32>,
    title: String,
    cover: String,
}

#[derive(State, Debug, Default)]
pub(crate) struct Downloads {
    items: Tracked<Queue<Saved>>,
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
        let (id, cancel) = self.downloads.items.begin(Saved {
            bvid: wanted.bvid.clone(),
            part: wanted.part,
            title: wanted.title.clone(),
            cover: wanted.cover,
        });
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
        let Some(saved) = self.downloads.items.start_saving(id).cloned() else {
            return;
        };
        let folder = self.preferences.folder();
        let (progress, fractions) = futures_channel::mpsc::unbounded::<f32>();
        stream_keyed(
            ("bilibili-download", id),
            fractions,
            move |bili: &mut Bili, fraction: f32| bili.downloads.items.advance(id, fraction),
        );
        spawn_blocking(
            move || {
                bilibili_client::save_download(
                    &plan,
                    &saved.title,
                    &saved.bvid,
                    saved.part,
                    &folder,
                    &cancel,
                    report_steps(|fraction| {
                        if progress.unbounded_send(fraction).is_err() {
                            tracing::debug!("the window closed during a bilibili download");
                        }
                    }),
                )
            },
            move |bili: &mut Bili, saved: Result<PathBuf, social_download::Error>| match saved {
                Ok(path) => bili.downloads.items.finish(id, path),
                Err(social_download::Error::Cancelled) => bili.downloads.items.cancel(id),
                Err(error) => bili.download_failed(id, error.to_string()),
            },
        );
    }

    fn download_failed(&mut self, id: u64, reason: String) {
        tracing::warn!("bilibili download failed: {reason}");
        self.downloads.items.fail(id, reason);
    }

    pub(crate) fn cancel_download(&mut self, id: u64) {
        self.downloads.items.cancel(id);
    }

    pub(crate) fn forget_download(&mut self, id: u64) {
        motion::reshape();
        self.downloads.items.forget(id);
    }

    pub(crate) fn active_downloads(&self) -> usize {
        self.downloads.items.active()
    }

    pub(crate) fn closing_downloads(&mut self) {
        self.downloads.items.cancel_all();
    }
}

pub(crate) fn view(bili: &Bili) -> Element {
    let open_folder = social_surface::downloads::open_folder_button(bili.preferences.folder());
    let items = bili.downloads.items.entries().to_vec();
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
        Some(open_folder),
        None,
        body,
    )
}

fn line(entry: &Entry<Saved>) -> Element {
    let saved = &entry.subject;
    let title = match saved.part.filter(|part| *part > 1) {
        Some(part) => format!("{} · P{part}", saved.title),
        None => saved.title.clone(),
    };
    social_surface::downloads::line(
        entry,
        pictures::cover(&saved.cover, THUMB, 8.0),
        title,
        Bili::cancel_download,
        Bili::forget_download,
    )
}
