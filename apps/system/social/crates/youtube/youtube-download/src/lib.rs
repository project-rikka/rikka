use std::path::{Path, PathBuf};

use rikka_innertube::Innertube;
use rikka_types::{CancelToken, Locator};
use social_download::Merge;
use youtube_api::Video;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Stream(#[from] youtube_stream::Error),

    #[error("live streams cannot be saved")]
    Live,

    #[error(transparent)]
    Save(#[from] social_download::Error),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub merge: Merge,
    pub height: u32,
}

pub async fn plan(tube: &Innertube, video: &Video, ceiling: Option<u32>) -> Result<Plan, Error> {
    let streams = youtube_stream::resolve(tube, &video.id).await?;
    if streams.live {
        return Err(Error::Live);
    }
    let pick = streams
        .master
        .pick(ceiling, None)
        .ok_or_else(|| youtube_stream::Error::NoStream(video.id.to_string()))?;
    let sound = pick
        .sound
        .ok_or_else(|| youtube_stream::Error::NoStream(video.id.to_string()))?;
    Ok(Plan {
        merge: Merge {
            picture: Locator::remote(pick.picture.url.clone()),
            sound: Locator::remote(sound.url.clone()),
            length: streams.length.or(video.length),
        },
        height: pick.picture.tier(),
    })
}

pub fn save(
    plan: &Plan,
    video: &Video,
    folder: &Path,
    cancel: &CancelToken,
    progress: impl FnMut(f32),
) -> Result<PathBuf, Error> {
    let stem = social_download::file_stem(&video.title, video.id.as_str());
    Ok(social_download::save(
        &plan.merge,
        folder,
        &stem,
        cancel,
        progress,
    )?)
}
