use std::path::PathBuf;
use std::sync::Arc;

use fanbox_api::{Article, Comment, Piece, PostId};
use rikka_app::prelude::*;
use rikka_dirs::UserDirs;

use crate::hub::{Fanbox, Replying, Viewing};

const FOLDER: &str = "FANBOX";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Saving {
    pub(crate) url: String,
    pub(crate) name: String,
}

fn post_folder(article: &Article) -> PathBuf {
    let creator = rikka_format::safe_file_name(&article.post.author.name)
        .unwrap_or_else(|| article.post.creator.clone());
    let title = rikka_format::safe_file_name(&article.post.title).unwrap_or_default();
    UserDirs::load()
        .downloads()
        .join(FOLDER)
        .join(creator)
        .join(format!("{title} ({})", article.post.id))
}

pub(crate) fn every_saving(article: &Article) -> Vec<Saving> {
    let mut index = 0;
    article
        .pieces
        .iter()
        .filter_map(|piece| match piece {
            Piece::Image(image) => {
                index += 1;
                Some(Saving {
                    url: image.original.clone(),
                    name: format!("{index:03}.{}", image.extension),
                })
            }
            Piece::File(file) => Some(Saving {
                url: file.url.clone(),
                name: file.file_name(),
            }),
            _ => None,
        })
        .collect()
}

impl Fanbox {
    pub(crate) fn like(&mut self, id: PostId) {
        let Some(client) = self.client() else {
            return;
        };
        self.here_mut().feeds.patch_like(&id);
        spawn(
            async move { client.like(id).await },
            |fanbox: &mut Fanbox, result: fanbox_api::Result<()>| match result {
                Ok(()) => skip_view(),
                Err(error) => fanbox.failed(&error),
            },
        );
    }

    pub(crate) fn follow(&mut self, user: String, follow: bool) {
        let Some(client) = self.client() else {
            return;
        };
        self.here_mut().feeds.patch_follow(&user, follow);
        let patched = user.clone();
        spawn(
            async move { client.follow(user, follow).await },
            move |fanbox: &mut Fanbox, result: fanbox_api::Result<()>| match result {
                Ok(()) => skip_view(),
                Err(error) => {
                    fanbox.here_mut().feeds.patch_follow(&patched, !follow);
                    fanbox.failed(&error);
                }
            },
        );
    }

    pub(crate) fn reply_to(&mut self, post: PostId, root: String, parent: String, name: String) {
        self.here_mut().composer.replying.set(Some(Replying {
            post,
            root,
            parent,
            name,
        }));
    }

    pub(crate) fn cancel_reply(&mut self) {
        self.here_mut().composer.replying.set(None);
    }

    pub(crate) fn send_comment(&mut self, post: PostId) {
        let Some(client) = self.client() else {
            return;
        };
        let body = self.here().composer.draft.text().trim().to_owned();
        if body.is_empty() || *self.here().composer.sending {
            return;
        }
        let parent = self
            .here()
            .composer
            .replying
            .as_ref()
            .filter(|replying| replying.post == post)
            .map(|replying| (replying.root.clone(), replying.parent.clone()));
        self.here_mut().composer.sending.set(true);
        let refreshed = post.clone();
        spawn_keyed(
            "fanbox-comment-send",
            async move { client.comment(post, body, parent).await },
            move |fanbox: &mut Fanbox, result: fanbox_api::Result<()>| {
                fanbox.here_mut().composer.sending.set(false);
                match result {
                    Ok(()) => {
                        fanbox.here_mut().composer.draft.set_text("");
                        fanbox.cancel_reply();
                        fanbox.here_mut().feeds.forget_thread(&refreshed);
                        fanbox.load_thread(refreshed.clone(), false);
                    }
                    Err(error) => fanbox.failed(&error),
                }
            },
        );
    }

    pub(crate) fn delete_comment(&mut self, post: PostId, comment: &Comment) {
        let Some(client) = self.client() else {
            return;
        };
        let id = comment.id.clone();
        spawn(
            async move { client.delete_comment(id).await },
            move |fanbox: &mut Fanbox, result: fanbox_api::Result<()>| match result {
                Ok(()) => {
                    fanbox.here_mut().feeds.forget_thread(&post);
                    fanbox.load_thread(post.clone(), false);
                }
                Err(error) => fanbox.failed(&error),
            },
        );
    }

    pub(crate) fn save(&mut self, article: Arc<Article>, savings: Vec<Saving>) {
        let Some(client) = self.client() else {
            return;
        };
        if savings.is_empty() {
            return;
        }
        let folder = post_folder(&article);
        self.show_toast(tr!("fanbox.save.started").to_string());
        spawn(
            async move {
                let count = savings.len();
                for (index, saving) in savings.into_iter().enumerate() {
                    let name = rikka_format::safe_file_name(&saving.name)
                        .unwrap_or_else(|| format!("{:03}", index + 1));
                    client.download(saving.url, folder.join(name)).await?;
                }
                Ok::<_, fanbox_api::Error>((count, folder))
            },
            |fanbox: &mut Fanbox, result: fanbox_api::Result<(usize, PathBuf)>| match result {
                Ok((count, folder)) => fanbox.show_toast(
                    tr!(
                        "fanbox.save.done",
                        count = count as i64,
                        folder = &folder.display().to_string()
                    )
                    .to_string(),
                ),
                Err(error) => fanbox.failed(&error),
            },
        );
    }

    pub(crate) fn view_image(&mut self, article: Arc<Article>, index: usize) {
        self.here_mut()
            .viewing
            .set(Some(Viewing { article, index }));
    }

    pub(crate) fn show_image(&mut self, index: usize) {
        let Some(article) = self
            .here()
            .viewing
            .as_ref()
            .filter(|viewing| viewing.index != index)
            .map(|viewing| Arc::clone(&viewing.article))
        else {
            skip_view();
            return;
        };
        self.here_mut()
            .viewing
            .set(Some(Viewing { article, index }));
    }

    pub(crate) fn copy_link(&mut self, url: String) {
        rikka_ui::clipboard::set_text(&url);
        self.show_toast(tr!("fanbox.copied").to_string());
    }

    pub(crate) fn open_in_browser(&mut self, url: String) {
        if let Err(error) = rikka_open::open_link(&url) {
            self.show_toast(error.to_string());
        }
    }
}
