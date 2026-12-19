use std::path::{Path, PathBuf};
use std::sync::Arc;

use pixiv_api::{Error, Illust, IllustKind, Result, UgoiraQuality, User};
use rikka_format::safe_file_name;

use crate::client::Client;
use crate::ugoira::write_gif;

const GIF: &str = "gif";
const FALLBACK_EXTENSION: &str = "jpg";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pages {
    All,
    One(usize),
}

#[must_use]
pub fn artist_folder(root: &Path, user: &User) -> PathBuf {
    let name = safe_file_name(&format!("{} ({})", user.name, user.id))
        .unwrap_or_else(|| user.id.to_string());
    root.join(name)
}

fn stem(illust: &Illust) -> String {
    let title = safe_file_name(&illust.title).unwrap_or_default();
    match title.is_empty() {
        true => illust.id.to_string(),
        false => format!("{title} ({})", illust.id),
    }
}

fn extension(url: &str) -> &str {
    url.rsplit('/')
        .next()
        .and_then(|name| name.rsplit_once('.'))
        .map(|(_, extension)| extension)
        .filter(|extension| !extension.is_empty() && extension.len() <= 5)
        .unwrap_or(FALLBACK_EXTENSION)
}

fn storage(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |error| Error::Storage(format!("{}: {error}", path.display()))
}

impl Client {
    pub async fn save(
        &self,
        illust: Arc<Illust>,
        pages: Pages,
        root: PathBuf,
    ) -> Result<Vec<PathBuf>> {
        let folder = artist_folder(&root, &illust.user);
        let made = folder.clone();
        tokio_blocking(move || {
            std::fs::create_dir_all(&made).map_err(|error| Error::Storage(error.to_string()))
        })
        .await?;
        if illust.kind == IllustKind::Ugoira {
            return self
                .save_animation(&illust, &folder)
                .await
                .map(|path| vec![path]);
        }
        let single = illust.pages.len() == 1;
        let chosen: Vec<usize> = match pages {
            Pages::All => (0..illust.pages.len()).collect(),
            Pages::One(index) => vec![index.min(illust.pages.len().saturating_sub(1))],
        };
        let mut saved = Vec::with_capacity(chosen.len());
        for index in chosen {
            let Some(url) = illust.pages.get(index).and_then(|page| page.best()) else {
                continue;
            };
            let name = match single {
                true => format!("{}.{}", stem(&illust), extension(url)),
                false => format!("{}_p{index}.{}", stem(&illust), extension(url)),
            };
            let path = folder.join(name);
            let bytes = self.picture(url.to_owned()).await?;
            let written = path.clone();
            tokio_blocking(move || rikka_fs::replace(&written, &bytes).map_err(storage(&written)))
                .await?;
            saved.push(path);
        }
        Ok(saved)
    }

    async fn save_animation(&self, illust: &Illust, folder: &Path) -> Result<PathBuf> {
        let ugoira = self.ugoira(illust.id).await?;
        let animation = self.animation(ugoira, UgoiraQuality::Large).await?;
        let path = folder.join(format!("{}.{GIF}", stem(illust)));
        let written = path.clone();
        tokio_blocking(move || {
            let staged = rikka_fs::Replace::new(&written)
                .stage()
                .map_err(storage(&written))?;
            write_gif(&animation, staged.path())?;
            staged.commit().map_err(storage(&written))
        })
        .await?;
        Ok(path)
    }
}

async fn tokio_blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    crate::runtime::run(async move {
        tokio::task::spawn_blocking(work)
            .await
            .map_err(|_| Error::Cancelled)?
    })
    .await
}
