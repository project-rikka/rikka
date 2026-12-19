use std::path::{Path, PathBuf};

use bilibili_api::{Bvid, Cid, Codec, Error, Result, Sound};
use rikka_types::CancelToken;
use social_download::Merge;

use crate::client::{Client, video_locator};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadPlan {
    pub merge: Merge,
    pub height: u32,
}

impl Client {
    pub async fn plan_download(
        &self,
        bvid: &Bvid,
        cid: Cid,
        ceiling: Option<u32>,
        codecs: &[Codec],
    ) -> Result<DownloadPlan> {
        let info = self.play(bvid, cid).await?;
        let no_stream = || Error::Unreadable("no downloadable stream".to_owned());
        if let Some(pick) = info.pick(ceiling, codecs, Sound::Lossless) {
            let picture = pick.video.source.best().ok_or_else(no_stream)?;
            let sound = pick
                .audio
                .and_then(|audio| audio.source.best())
                .unwrap_or(picture);
            return Ok(DownloadPlan {
                merge: Merge {
                    picture: video_locator(picture),
                    sound: video_locator(sound),
                    length: Some(info.duration).filter(|length| !length.is_zero()),
                },
                height: pick.video.height,
            });
        }
        let progressive = info
            .progressive
            .as_ref()
            .and_then(|source| source.best())
            .ok_or_else(no_stream)?;
        let locator = video_locator(progressive);
        Ok(DownloadPlan {
            merge: Merge {
                picture: locator.clone(),
                sound: locator,
                length: Some(info.duration).filter(|length| !length.is_zero()),
            },
            height: 0,
        })
    }
}

pub fn save_download(
    plan: &DownloadPlan,
    title: &str,
    bvid: &Bvid,
    part: Option<u32>,
    folder: &Path,
    cancel: &CancelToken,
    progress: impl FnMut(f32),
) -> std::result::Result<PathBuf, social_download::Error> {
    let id = match part.filter(|part| *part > 1) {
        Some(part) => format!("{bvid} P{part}"),
        None => bvid.to_string(),
    };
    let stem = social_download::file_stem(title, &id);
    social_download::save(&plan.merge, folder, &stem, cancel, progress)
}
