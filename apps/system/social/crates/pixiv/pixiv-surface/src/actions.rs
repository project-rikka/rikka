use std::path::PathBuf;
use std::sync::Arc;

use pixiv_api::{
    BookmarkDetail, Comment, CommentId, Illust, Novel, NovelId, NovelText, Speech, Stamp, Subject,
    UserId, Visibility,
};
use pixiv_client::Pages;
use rikka_app::prelude::*;
use rikka_dialog::{Chooser, ChooserResponse};

use crate::hub::{Marking, Pixiv, Replying};

impl Pixiv {
    fn patch_bookmark(&mut self, key: &str, subject: Subject, bookmarked: bool) {
        for id in self.views_of(key) {
            if let Some(view) = self.views.get_mut(&id) {
                match subject {
                    Subject::Illust(illust) => view
                        .feeds
                        .patch_illust(illust, |known| known.with_bookmark(bookmarked)),
                    Subject::Novel(novel) => view
                        .feeds
                        .patch_novel(novel, |known| known.with_bookmark(bookmarked)),
                }
            }
        }
    }

    pub(crate) fn toggle_bookmark(&mut self, subject: Subject, bookmarked: bool) {
        self.bookmark(subject, bookmarked, Visibility::Public, Vec::new());
    }

    pub(crate) fn bookmark(
        &mut self,
        subject: Subject,
        bookmarked: bool,
        visibility: Visibility,
        tags: Vec<String>,
    ) {
        let Some(key) = self.current_key().map(str::to_owned) else {
            return;
        };
        self.bookmark_as(key, subject, bookmarked, visibility, tags);
    }

    pub(crate) fn bookmark_as(
        &mut self,
        key: String,
        subject: Subject,
        bookmarked: bool,
        visibility: Visibility,
        tags: Vec<String>,
    ) {
        let Some(client) = self.client_of(&key) else {
            return;
        };
        self.patch_bookmark(&key, subject, bookmarked);
        spawn(
            async move {
                match bookmarked {
                    true => client.bookmark(subject, visibility, tags).await,
                    false => client.unbookmark(subject).await,
                }
            },
            move |pixiv: &mut Pixiv, result: pixiv_api::Result<()>| match result {
                Ok(()) => skip_view(),
                Err(error) => {
                    pixiv.patch_bookmark(&key, subject, !bookmarked);
                    match error.is_signed_out() {
                        true => pixiv.signed_out(&key),
                        false => pixiv.tell(error.to_string()),
                    }
                }
            },
        );
    }

    pub(crate) fn open_marking(&mut self, subject: Subject) {
        let Some(client) = self.client() else {
            return;
        };
        self.here_mut().marking.set(Some(Marking {
            subject,
            visibility: Visibility::Public,
            tags: Vec::new(),
            bookmarked: false,
            loading: true,
        }));
        spawn_keyed(
            "pixiv-bookmark-detail",
            async move { client.bookmark_detail(subject).await },
            move |pixiv: &mut Pixiv, result: pixiv_api::Result<BookmarkDetail>| {
                let Some(marking) = pixiv
                    .here()
                    .marking
                    .as_ref()
                    .filter(|marking| marking.subject == subject)
                else {
                    return;
                };
                let mut marking = marking.clone();
                marking.loading = false;
                match result {
                    Ok(detail) => {
                        marking.bookmarked = detail.bookmarked;
                        marking.visibility = detail.visibility;
                        marking.tags = detail
                            .tags
                            .into_iter()
                            .map(|tag| (tag.name, tag.registered))
                            .collect();
                    }
                    Err(error) => pixiv.show_toast(error.to_string()),
                }
                pixiv.here_mut().marking.set(Some(marking));
            },
        );
    }

    pub(crate) fn mark_visibility(&mut self, visibility: Visibility) {
        if let Some(mut marking) = (*self.here().marking).clone() {
            marking.visibility = visibility;
            self.here_mut().marking.set(Some(marking));
        }
    }

    pub(crate) fn mark_tag(&mut self, index: usize) {
        if let Some(mut marking) = (*self.here().marking).clone()
            && let Some(tag) = marking.tags.get_mut(index)
        {
            tag.1 = !tag.1;
            self.here_mut().marking.set(Some(marking));
        }
    }

    pub(crate) fn close_marking(&mut self) {
        self.here_mut().marking.set(None);
    }

    pub(crate) fn save_marking(&mut self, keep: bool) {
        let Some(marking) = (*self.here().marking).clone() else {
            return;
        };
        self.close_marking();
        let tags = marking
            .tags
            .iter()
            .filter(|(_, registered)| *registered)
            .map(|(name, _)| name.clone())
            .collect();
        self.bookmark(marking.subject, keep, marking.visibility, tags);
    }

    pub(crate) fn follow(&mut self, user: UserId, follow: bool, visibility: Visibility) {
        let Some(client) = self.client() else {
            return;
        };
        self.here_mut().feeds.patch_follow(user, follow);
        spawn(
            async move {
                match follow {
                    true => client.follow(user, visibility).await,
                    false => client.unfollow(user).await,
                }
            },
            move |pixiv: &mut Pixiv, result: pixiv_api::Result<()>| match result {
                Ok(()) => skip_view(),
                Err(error) => {
                    pixiv.here_mut().feeds.patch_follow(user, !follow);
                    pixiv.failed(&error);
                }
            },
        );
    }

    pub(crate) fn reply_to(&mut self, subject: Subject, parent: Option<(CommentId, String)>) {
        self.here_mut()
            .composer
            .replying
            .set(Some(Replying { subject, parent }));
    }

    pub(crate) fn cancel_reply(&mut self, subject: Subject) {
        self.here_mut().composer.replying.set(Some(Replying {
            subject,
            parent: None,
        }));
    }

    pub(crate) fn toggle_stamps(&mut self) {
        let shown = !*self.here().composer.stamps;
        self.here_mut().composer.stamps.set(shown);
        if shown {
            self.load_stamps();
        }
    }

    fn load_stamps(&mut self) {
        let Some(key) = self.current_key().map(str::to_owned) else {
            return;
        };
        if self
            .linked(&key)
            .is_some_and(|linked| linked.stamps.is_some())
        {
            return;
        }
        let Some(client) = self.client() else {
            return;
        };
        spawn_keyed(
            "pixiv-stamps",
            async move { client.stamps().await },
            move |pixiv: &mut Pixiv, result: pixiv_api::Result<Vec<Stamp>>| match result {
                Ok(stamps) => {
                    if let Some(linked) = pixiv.linked_mut(&key) {
                        linked.stamps.set(Some(Arc::from(stamps)));
                    }
                }
                Err(error) => pixiv.failed(&error),
            },
        );
    }

    pub(crate) fn stamps(&self) -> Option<Arc<[Stamp]>> {
        self.here_linked()
            .and_then(|linked| (*linked.stamps).clone())
    }

    pub(crate) fn send_comment(&mut self, subject: Subject) {
        let text = self.here().composer.draft.text().trim().to_owned();
        if text.is_empty() {
            return;
        }
        self.speak(subject, Speech::Text(text));
    }

    pub(crate) fn send_stamp(&mut self, subject: Subject, stamp: u64) {
        self.here_mut().composer.stamps.set(false);
        self.speak(subject, Speech::Stamp(stamp));
    }

    fn speak(&mut self, subject: Subject, speech: Speech) {
        let Some(client) = self.client() else {
            return;
        };
        if *self.here().composer.sending {
            return;
        }
        let parent = self
            .here()
            .composer
            .replying
            .as_ref()
            .filter(|replying| replying.subject == subject)
            .and_then(|replying| replying.parent.as_ref())
            .map(|(id, _)| *id);
        self.here_mut().composer.sending.set(true);
        let text = matches!(speech, Speech::Text(_));
        spawn_keyed(
            "pixiv-comment-send",
            async move { client.comment(subject, speech, parent).await },
            move |pixiv: &mut Pixiv, result: pixiv_api::Result<Comment>| {
                pixiv.here_mut().composer.sending.set(false);
                match result {
                    Ok(comment) => {
                        if text {
                            pixiv.here_mut().composer.draft.set_text("");
                        }
                        pixiv.cancel_reply(subject);
                        pixiv.here_mut().feeds.add_comment(subject, parent, comment);
                    }
                    Err(error) => pixiv.failed(&error),
                }
            },
        );
    }

    pub(crate) fn delete_comment(&mut self, subject: Subject, comment: CommentId) {
        let Some(client) = self.client() else {
            return;
        };
        spawn(
            async move { client.delete_comment(subject, comment).await },
            move |pixiv: &mut Pixiv, result: pixiv_api::Result<()>| match result {
                Ok(()) => pixiv.here_mut().feeds.remove_comment(subject, comment),
                Err(error) => pixiv.failed(&error),
            },
        );
    }

    pub(crate) fn save(&mut self, illust: Arc<Illust>, pages: Pages) {
        let Some(client) = self.client() else {
            return;
        };
        let folder = self.preferences.folder();
        self.show_toast(tr!("pixiv.save.started").to_string());
        spawn(
            async move { client.save(illust, pages, folder).await },
            |pixiv: &mut Pixiv, result: pixiv_api::Result<Vec<PathBuf>>| match result {
                Ok(saved) => {
                    let message = match saved.first().and_then(|path| path.parent()) {
                        Some(folder) => tr!(
                            "pixiv.save.done",
                            count = saved.len() as i64,
                            folder = &folder.display().to_string()
                        )
                        .to_string(),
                        None => tr!("pixiv.save.nothing").to_string(),
                    };
                    pixiv.show_toast(message);
                }
                Err(error) => pixiv.failed(&error),
            },
        );
    }

    pub(crate) fn save_novel(&mut self, novel: Arc<Novel>, text: Arc<NovelText>) {
        let folder = pixiv_client::artist_folder(&self.preferences.folder(), &novel.user);
        let title = rikka_format::safe_file_name(&novel.title).unwrap_or_default();
        let path = folder.join(format!("{title} ({}).txt", novel.id));
        spawn_blocking(
            move || {
                std::fs::create_dir_all(&folder)
                    .and_then(|()| rikka_fs::replace(&path, text.plain_text()))
                    .map(|()| path)
                    .map_err(|error| error.to_string())
            },
            |pixiv: &mut Pixiv, result: Result<PathBuf, String>| match result {
                Ok(path) => pixiv.show_toast(
                    tr!("pixiv.save.novel", path = &path.display().to_string()).to_string(),
                ),
                Err(error) => pixiv.show_toast(error),
            },
        );
    }

    pub(crate) fn set_marker(&mut self, novel: NovelId, page: usize) {
        let Some(client) = self.client() else {
            return;
        };
        let page = u32::try_from(page + 1).unwrap_or(u32::MAX);
        spawn(
            async move { client.set_marker(novel, page).await },
            move |pixiv: &mut Pixiv, result: pixiv_api::Result<()>| match result {
                Ok(()) => {
                    pixiv.show_toast(tr!("pixiv.novel.marked", page = i64::from(page)).to_string())
                }
                Err(error) => pixiv.failed(&error),
            },
        );
    }

    pub(crate) fn turn_page(&mut self, novel: NovelId, page: usize) {
        self.here_mut().reading.insert(novel, page);
        self.here().page_place.top();
    }

    pub(crate) fn choose_folder(&mut self) {
        let parent = window_identifier();
        let current = self.preferences.folder();
        spawn_blocking(
            move || {
                Chooser::open(tr!("pixiv.preferences.folder").to_string())
                    .parent(parent)
                    .directory(true)
                    .current_folder(current)
                    .run()
                    .map_err(|error| error.to_string())
            },
            |pixiv: &mut Pixiv, chosen: Result<ChooserResponse, String>| match chosen {
                Ok(ChooserResponse::Files(paths)) => {
                    if let Some(folder) = paths.into_iter().next() {
                        pixiv.preferences.choices.folder = Some(folder);
                        pixiv.preferences.save();
                        pixiv.chosen.changed();
                    }
                }
                Ok(ChooserResponse::Cancelled) => skip_view(),
                Err(error) => pixiv.show_toast(error),
            },
        );
    }

    pub(crate) fn copy_link(&mut self, url: String) {
        rikka_ui::clipboard::set_text(&url);
        self.show_toast(tr!("pixiv.copied").to_string());
    }

    pub(crate) fn open_in_browser(&mut self, url: String) {
        if let Err(error) = rikka_open::open_link(&url) {
            self.show_toast(error.to_string());
        }
    }
}
