use std::sync::{Arc, OnceLock};

use fanbox_client::Client;
use rikka_app::prelude::*;
use rikka_net::DiskCache;

use crate::hub::Fanbox;

const PRIVATE_HOST: &str = "https://downloads.fanbox.cc/";

fn cache() -> Option<&'static DiskCache> {
    static CACHE: OnceLock<Option<DiskCache>> = OnceLock::new();
    CACHE
        .get_or_init(|| social_surface::pictures::disk_cache("fanbox"))
        .as_ref()
}

pub(crate) fn fetched(fanbox: &Fanbox, url: &str) -> Option<Arc<[u8]>> {
    fetching(fanbox.client(), url).ready().cloned()
}

pub(crate) fn fetching(client: Option<Client>, url: &str) -> Fetch<Arc<[u8]>> {
    if !url.starts_with(PRIVATE_HOST) {
        return social_surface::pictures::fetching(url);
    }
    let Some(client) = client else {
        return Fetch::Loading;
    };
    let url = url.to_owned();
    fetch(
        ("fanbox-private-picture", url.clone()),
        move || async move {
            if let Some(cached) = cache().and_then(|cache| cache.read(&url)) {
                return Ok::<Arc<[u8]>, fanbox_api::Error>(cached.into());
            }
            let bytes = client.picture(url.clone()).await?;
            if let Some(cache) = cache()
                && let Err(error) = cache.write(&url, &bytes)
            {
                tracing::debug!("failed to cache a FANBOX picture: {error}");
            }
            Ok(Arc::from(&bytes[..]))
        },
    )
}

pub(crate) fn framed(
    fanbox: &Fanbox,
    url: Option<&str>,
    width: f32,
    height: f32,
    radius: f32,
) -> Element {
    let face = match url.and_then(|url| fetched(fanbox, url)) {
        Some(bytes) => image(bytes)
            .fit(ImageFit::Cover)
            .radius(radius)
            .fill()
            .any(),
        None => Element::empty(),
    };
    container(face)
        .background(palette().surface_variant)
        .radius(radius)
        .size(Length::px(width), Length::px(height))
        .clip_content()
        .any()
}

pub(crate) fn face(url: Option<&str>, name: &str, side: f32) -> Avatar {
    social_surface::pictures::face(url, name, side)
}
